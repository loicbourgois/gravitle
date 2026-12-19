# Reasoning

Code inspection found substantial duplication in model routing, model-list validation, YAML handling, prompt rendering, and OpenRouter transport. Shared internal helpers remove those repeated maintenance points.

Command-specific logging, concurrency, validation, and `flag` behavior remain distinct. Small path-suffix helpers remain unchanged. No refactoring TODO markers were supplied.

# Executive summary

- Share common `code`, `code_review`, and `refactor` logic within the existing `code` implementation file.
- Consolidate OpenRouter HTTP transport without merging different request policies.
- Preserve public entry points and command-specific behavior.
- Logs: none supplied. Verification: code inspection only; nothing was run.

# Updates

## file://./../../../../../gravitle/cli/src/commands/code/mod.rs

### Replace the file with shared internal helpers and the existing command workflow

````rust
#[cfg(test)]
mod tests;

#[cfg(test)]
use shared::input_path;

use serde_json::Value;
use shared::{Model, Result, render_prompt, render_section, strings};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

pub(super) mod shared {
    use serde_json::{Value, json};
    use std::{
        collections::HashSet,
        error::Error,
        fs,
        path::{Path, PathBuf},
        time::Duration,
    };

    pub(crate) type Result<T> = std::result::Result<T, Box<dyn Error>>;

    #[derive(Debug, PartialEq, Eq)]
    pub(crate) struct Model {
        pub(super) router: Option<String>,
        pub(super) provider: String,
        pub(super) model: String,
        pub(super) reasoning: String,
    }

    impl Model {
        pub(crate) fn parse(value: &str) -> Result<Self> {
            let parts: Vec<_> = value.split('/').collect();

            if parts.iter().any(|part| {
                part.is_empty()
                    || matches!(*part, "." | "..")
                    || !part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
            }) {
                return Err(format!("Invalid model route: {value}").into());
            }

            match parts.as_slice() {
                ["openrouter", provider, namespace, model, reasoning] => Ok(Self {
                    router: Some("openrouter".into()),
                    provider: (*provider).into(),
                    model: format!("{namespace}/{model}"),
                    reasoning: (*reasoning).into(),
                }),
                ["openai", model, reasoning] => Ok(Self {
                    router: None,
                    provider: "openai".into(),
                    model: (*model).into(),
                    reasoning: (*reasoning).into(),
                }),
                _ => Err(format!("Unsupported model route: {value}").into()),
            }
        }

        pub(crate) fn parse_all(values: &[String]) -> Result<Vec<Self>> {
            let models = values
                .iter()
                .map(|value| Self::parse(value))
                .collect::<Result<Vec<_>>>()?;

            if models.is_empty() {
                return Err("models must contain at least one model".into());
            }

            let mut output_names = HashSet::new();
            for model in &models {
                if !output_names.insert(model.short_name().to_owned()) {
                    return Err(format!(
                        "Models have colliding response filenames: {}",
                        model.short_name()
                    )
                    .into());
                }
            }

            Ok(models)
        }

        pub(crate) fn short_name(&self) -> &str {
            self.model.rsplit('/').next().unwrap_or(&self.model)
        }

        pub(crate) fn call(&self, prompt: &str) -> Result<String> {
            if self.router.as_deref() == Some("openrouter") {
                return crate::openrouter::call_openrouter_routed(
                    &crate::openrouter::openrouter_api_key()?,
                    &self.provider,
                    &self.model,
                    &self.reasoning,
                    prompt,
                );
            }

            let key = std::env::var("OPENAI_API_KEY").map_err(|_| "OPENAI_API_KEY is not set")?;

            if key.trim().is_empty() {
                return Err("OPENAI_API_KEY is empty".into());
            }

            let response = reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(5 * 60))
                .build()?
                .post("https://api.openai.com/v1/chat/completions")
                .bearer_auth(key.trim())
                .json(&json!({
                    "model": self.model,
                    "reasoning_effort": self.reasoning,
                    "messages": [{"role": "user", "content": prompt}]
                }))
                .send()?;

            let status = response.status();
            let body = response.text()?;

            if !status.is_success() {
                return Err(format!("OpenAI request failed with {status}: {body}").into());
            }

            let parsed: Value = serde_json::from_str(&body)?;
            let content = parsed["choices"][0]["message"]["content"]
                .as_str()
                .filter(|content| !content.trim().is_empty())
                .ok_or("OpenAI response is missing nonempty message content")?;

            Ok(content.to_owned())
        }
    }

    pub(crate) fn strings(
        document: &Value,
        field: &str,
        required: bool,
    ) -> Result<Vec<String>> {
        let Some(value) = document.get(field) else {
            return if required {
                Err(format!("Missing YAML field: {field}").into())
            } else {
                Ok(Vec::new())
            };
        };

        value
            .as_array()
            .ok_or_else(|| format!("{field} must be a list").into())
            .and_then(|values| {
                values
                    .iter()
                    .map(|value| {
                        value
                            .as_str()
                            .filter(|value| !value.trim().is_empty())
                            .map(str::to_owned)
                            .ok_or_else(|| {
                                format!("{field} entries must be nonempty strings").into()
                            })
                    })
                    .collect()
            })
    }

    pub(crate) fn render_prompt(template: &str, replacements: &[(&str, &str)]) -> String {
        let mut rendered = String::new();
        let mut remaining = template;

        while let Some(index) = remaining.find('{') {
            rendered.push_str(&remaining[..index]);
            remaining = &remaining[index..];

            if let Some(&(placeholder, value)) = replacements
                .iter()
                .find(|&&(placeholder, _)| remaining.starts_with(placeholder))
            {
                rendered.push_str(value);
                remaining = &remaining[placeholder.len()..];
            } else {
                rendered.push('{');
                remaining = &remaining[1..];
            }
        }

        rendered.push_str(remaining);
        rendered
    }

    pub(crate) fn render_section(
        base: &Path,
        field: &str,
        inputs: &[String],
        display_path: fn(&Path) -> String,
    ) -> Result<String> {
        let mut section = String::new();

        for input in inputs {
            let source = input_path(base, input);
            let contents = fs::read_to_string(&source).map_err(|error| {
                format!(
                    "Could not read {field} input {input:?} (resolved to {}): {error}",
                    display_path(&source)
                )
            })?;

            // Keep embedded Markdown fences inside this file's content block.
            let fence = "`".repeat(
                contents
                    .split(|character| character != '`')
                    .map(str::len)
                    .max()
                    .unwrap_or(0)
                    .max(2)
                    + 1,
            );

            section.push_str(&format!(
                "## {field}: {input}\n\n{fence}\n{contents}\n{fence}\n\n"
            ));
        }

        Ok(section)
    }

    pub(super) fn input_path(base: &Path, input: &str) -> PathBuf {
        base.join(input.strip_prefix("file://").unwrap_or(input))
    }
}

enum ResponseStatus {
    Error,
    MissingContext,
    Review,
    Ok,
}

impl ResponseStatus {
    fn parse(response: &str) -> Self {
        let status = response
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect::<String>()
            .to_lowercase();

        match status.as_str() {
            "missingcontext" => Self::MissingContext,
            "review" => Self::Review,
            "ok" => Self::Ok,
            _ => Self::Error,
        }
    }

    fn symbol(&self) -> &'static str {
        match self {
            Self::Error => "❌",
            Self::MissingContext => "⚠️",
            Self::Review => "👀",
            Self::Ok => "✅",
        }
    }
}

struct CommandLog {
    file: File,
}

impl CommandLog {
    fn open() -> Result<Self> {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        let path =
            PathBuf::from(home).join("github.com/loicbourgois/gravitle/logs/commands/code.log");

        fs::create_dir_all(path.parent().ok_or("Invalid command log path")?)?;

        Ok(Self {
            file: File::create(path)?,
        })
    }

    fn message(&mut self, message: &str) -> io::Result<()> {
        let message = timestamped_message(message);
        let disk_message = std::env::var_os("HOME")
            .map(|home| {
                let home = home.to_string_lossy();
                let home = home.trim_end_matches('/');

                if home.is_empty() {
                    message.clone()
                } else {
                    message.replace(home, "~")
                }
            })
            .unwrap_or_else(|| message.clone());

        writeln!(self.file, "{disk_message}")?;
        self.file.flush()?;

        let stdout = io::stdout();
        writeln!(stdout.lock(), "{message}")
    }
}

pub fn run(path: &str) -> ExitCode {
    let mut log = match CommandLog::open() {
        Ok(log) => log,
        Err(error) => {
            eprintln!(
                "{}",
                timestamped_message(&format!("[ end ] failure: {error}"))
            );
            return ExitCode::FAILURE;
        }
    };

    match generate(Path::new(path), &mut log) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let message = format!("[ end ] failure: {error}");
            if log.message(&message).is_err() {
                eprintln!("{}", timestamped_message(&message));
            }
            ExitCode::FAILURE
        }
    }
}

fn appended_path(path: &Path, suffix: &str) -> PathBuf {
    let mut result: OsString = path.as_os_str().to_owned();
    result.push(suffix);
    PathBuf::from(result)
}

fn generate(path: &Path, log: &mut CommandLog) -> Result<()> {
    log.message(&format!("[start] g code {}", display_path(path)))?;

    let document: Value = serde_yaml::from_str(&fs::read_to_string(path)?)?;
    if !document.is_object() {
        return Err("WIP YAML must be a mapping".into());
    }

    let models = Model::parse_all(&strings(&document, "models", true)?)?;
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut sections = Vec::new();

    for (field, placeholder) in [
        ("references", "{files_references}"),
        ("specifications", "{files_specifications}"),
        ("implementation", "{files_implementation}"),
        ("logs", "{files_logs}"),
    ] {
        let inputs = strings(&document, field, false)?;
        sections.push((
            placeholder,
            render_section(base, field, &inputs, display_path)?,
        ));
    }

    let rules = strings(&document, "rules", false)?.join("\n");

    let mut replacements: Vec<(&str, &str)> = sections
        .iter()
        .map(|(placeholder, contents)| (*placeholder, contents.as_str()))
        .collect();

    replacements.push(("{rules}", rules.as_str()));

    let prompt = render_prompt(include_str!("prompt.md"), &replacements);

    let prompt_path = appended_path(path, ".cp.md");
    fs::write(&prompt_path, &prompt)?;
    log.message(&format!("[ wip ] writing {}", display_path(&prompt_path)))?;

    std::thread::scope(|scope| -> Result<()> {
        let mut workers = Vec::with_capacity(models.len());

        for model in &models {
            let route = format!("{}/{}/{}", model.provider, model.model, model.reasoning);
            let route = match &model.router {
                Some(router) => format!("{router}/{route}"),
                None => route,
            };

            log.message(&format!("[ wip ] asking {route}"))?;

            let prompt = &prompt;
            let worker = scope.spawn(move || {
                let response = model.call(prompt).map_err(|error| error.to_string())?;
                let status = ResponseStatus::parse(&response);
                let response_path = appended_path(path, &format!(".cr.{}.md", model.short_name()));

                fs::write(&response_path, response).map_err(|error| {
                    format!("Could not write {}: {error}", display_path(&response_path))
                })?;

                Ok::<(PathBuf, ResponseStatus), String>((response_path, status))
            });

            workers.push((model, worker));
        }

        let mut failures = Vec::new();

        for (model, worker) in workers {
            match worker
                .join()
                .unwrap_or_else(|_| Err("Request worker panicked".to_owned()))
            {
                Ok((response_path, status)) => {
                    log.message(&format!(
                        "[ wip ] {} {}",
                        status.symbol(),
                        display_path(&response_path)
                    ))?;

                    if matches!(status, ResponseStatus::Error) {
                        failures.push(format!(
                            "{}: response reports ERROR or has an unparseable status",
                            model.short_name()
                        ));
                    }
                }
                Err(error) => {
                    failures.push(format!("{}: {error}", model.short_name()));
                }
            }
        }

        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("\n").into())
        }
    })?;

    log.message("[ end ] success")?;
    Ok(())
}

fn timestamped_message(message: &str) -> String {
    let timestamp = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();

    message
        .split('\n')
        .map(|line| format!("[{timestamp}] {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn display_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME") {
        if let Ok(relative) = path.strip_prefix(Path::new(&home)) {
            return format!("~/{}", relative.display());
        }
    }

    path.display().to_string()
}
````

## file://./../../../../../gravitle/cli/src/commands/code_review/mod.rs

### Replace the file to reuse shared helpers while retaining review-specific validation and reporting

````rust
use super::code::shared::{Model, Result, render_prompt, render_section, strings};
use serde_json::Value;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

pub fn run(path: &str) -> ExitCode {
    match generate(Path::new(path)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let message = format!("Code review failed: {error}");
            crate::logging::record(&message);
            if crate::logging::command_message(&message).is_err() {
                eprintln!("{message}");
            }
            ExitCode::FAILURE
        }
    }
}

fn appended_path(path: &Path, suffix: &str) -> PathBuf {
    let mut result: OsString = path.as_os_str().to_owned();
    result.push(suffix);
    PathBuf::from(result)
}

fn generate(path: &Path) -> Result<()> {
    let document: Value = serde_yaml::from_str(&fs::read_to_string(path)?)?;
    if !document.is_object() {
        return Err("WIP YAML must be a mapping".into());
    }

    let models = Model::parse_all(&strings(&document, "models", true)?)?;

    let inputs = strings(&document, "implementation", true)?;
    if inputs.is_empty() {
        return Err("implementation must contain at least one file".into());
    }

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let implementation = render_section(base, "implementation", &inputs, |path| {
        path.display().to_string()
    })?;

    let rules = strings(&document, "rules", false)?.join("\n");
    let prompt = render_prompt(
        include_str!("prompt.md"),
        &[
            ("{files_implementation}", implementation.as_str()),
            ("{rules}", rules.as_str()),
        ],
    );

    let prompt_path = appended_path(path, ".crp.md");
    fs::write(&prompt_path, &prompt)?;
    crate::logging::command_message(&format!("Wrote {}", prompt_path.display()))?;

    std::thread::scope(|scope| -> Result<()> {
        let mut workers = Vec::with_capacity(models.len());

        for model in &models {
            let prompt = &prompt;
            let worker = scope.spawn(move || {
                let response = model.call(prompt).map_err(|error| error.to_string())?;
                let response_path = appended_path(path, &format!(".crr.{}.md", model.short_name()));

                fs::write(&response_path, response).map_err(|error| {
                    format!("Could not write {}: {error}", response_path.display())
                })?;

                Ok::<PathBuf, String>(response_path)
            });

            workers.push((model, worker));
        }

        let mut failures = Vec::new();

        for (model, worker) in workers {
            match worker
                .join()
                .unwrap_or_else(|_| Err("Request worker panicked".to_owned()))
            {
                Ok(response_path) => {
                    crate::logging::command_message(&format!(
                        "Wrote {}",
                        response_path.display()
                    ))?;
                }
                Err(error) => {
                    failures.push(format!("{}: {error}", model.short_name()));
                }
            }
        }

        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("\n").into())
        }
    })
}
````

## file://./../../../../../gravitle/cli/src/commands/refactor/mod.rs

### Replace the file to reuse shared helpers while retaining refactor-specific outputs

````rust
use super::code::shared::{Model, Result, render_prompt, render_section, strings};
use serde_json::Value;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

pub fn run(path: &str) -> ExitCode {
    match generate(Path::new(path)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let message = format!("Refactor failed: {error}");
            crate::logging::record(&message);
            if crate::logging::command_message(&message).is_err() {
                eprintln!("{message}");
            }
            ExitCode::FAILURE
        }
    }
}

fn appended_path(path: &Path, suffix: &str) -> PathBuf {
    let mut result: OsString = path.as_os_str().to_owned();
    result.push(suffix);
    PathBuf::from(result)
}

fn generate(path: &Path) -> Result<()> {
    let document: Value = serde_yaml::from_str(&fs::read_to_string(path)?)?;

    if !document.is_object() {
        return Err("WIP YAML must be a mapping".into());
    }

    let models = Model::parse_all(&strings(&document, "models", true)?)?;
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut sections = Vec::new();

    for (field, placeholder) in [
        ("implementation", "{files_implementation}"),
        ("logs", "{files_logs}"),
    ] {
        let inputs = strings(&document, field, false)?;
        sections.push((
            placeholder,
            render_section(base, field, &inputs, |path| path.display().to_string())?,
        ));
    }

    let rules = strings(&document, "rules", false)?.join("\n");
    let mut replacements: Vec<(&str, &str)> = sections
        .iter()
        .map(|(placeholder, contents)| (*placeholder, contents.as_str()))
        .collect();

    replacements.push(("{rules}", rules.as_str()));

    let prompt = render_prompt(include_str!("prompt.md"), &replacements);
    fs::write(appended_path(path, ".rfp.md"), &prompt)?;

    std::thread::scope(|scope| -> Result<()> {
        let workers: Vec<_> = models
            .iter()
            .map(|model| {
                let prompt = &prompt;
                let worker = scope.spawn(move || -> std::result::Result<(), String> {
                    let response = model.call(prompt).map_err(|error| error.to_string())?;
                    let response_path =
                        appended_path(path, &format!(".rfr.{}.md", model.short_name()));

                    fs::write(&response_path, response).map_err(|error| {
                        format!("Could not write {}: {error}", response_path.display())
                    })
                });

                (model, worker)
            })
            .collect();

        let failures: Vec<_> = workers
            .into_iter()
            .filter_map(|(model, worker)| {
                worker
                    .join()
                    .unwrap_or_else(|_| Err("Request worker panicked".to_owned()))
                    .err()
                    .map(|error| format!("{}: {error}", model.short_name()))
            })
            .collect();

        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("\n").into())
        }
    })
}
````

## file://./../../../../../gravitle/cli/src/openrouter/mod.rs

### Replace `call_openrouter_routed` and `call_openrouter`; add `send_request`

Keep the remaining functions unchanged.

````rust
pub fn call_openrouter_routed(
    api_key: &str,
    provider: &str,
    model: &str,
    reasoning: &str,
    prompt: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    send_request(
        api_key,
        &routed_request(provider, model, reasoning, prompt),
    )
}

pub fn call_openrouter(
    api_key: &str,
    model: &str,
    prompt: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    // https://openrouter.ai/docs/api_reference/responses/reasoning#reasoning-effort-levels
    let reasoning = match model {
        "openai/gpt-6.1-sol" => json!({
            "effort": "minimal"
        }),
        "anthropic/claude-opus-5.5" => json!({
            "effort": "minimal"
        }),
        "anthropic/claude-sonnet-5.5" => json!({
            "effort": "minimal"
        }),
        "mistralai/mistral-large-4-0" => json!({
            "effort": "minimal"
        }),
        "z-ai/glm-5.3-flashx" => json!({
            "effort": "minimal"
        }),
        "z-ai/glm-5.3-prime" => json!({
            "effort": "minimal"
        }),
        _ => json!({
            "effort": "none"
            , "exclude": true
        }),
    };

    send_request(
        api_key,
        &json!({
            "model": model,
            "messages": [
                {
                    "role": "user",
                    "content": prompt
                },
            ],
            "reasoning": reasoning,
            "provider": {
                "sort": "throughput"
                // https://openrouter.ai/docs/guides/routing/provider-selection
                , "allow_fallbacks": true
            },
            "service_tier": "priority",
            "plugins": []
        }),
    )
}

fn send_request(
    api_key: &str,
    request: &serde_json::Value,
) -> Result<String, Box<dyn std::error::Error>> {
    let response = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(5 * 60))
        .build()?
        .post("https://openrouter.ai/api/v1/chat/completions")
        .bearer_auth(api_key)
        .json(request)
        .send()?;

    let status = response.status();
    let body = response.text()?;

    if !status.is_success() {
        return Err(format!("OpenRouter request failed with {status}: {body}").into());
    }

    parse_response_content(&body)
}
````

# Status
REVIEW