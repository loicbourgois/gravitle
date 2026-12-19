# Reasoning

The review command is unimplemented and still dispatches to the legacy reviewer. Implement the WIP workflow using the existing code command’s model conventions, with review-specific outputs, logging, and status handling. Existing dependencies and the review prompt need no changes.

# Executive summary

- Implement YAML-driven review generation and model requests.
- Write `.rp.md` prompts, `.rr.<model_short>.md` responses, and timestamped, anonymized logs.
- Register the module and route `g review` to it.
- No tests added.

# Updates

## file://./../../../../../gravitle/cli/src/commands/review/mod.rs

### Implement the review command

```rust
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    error::Error,
    ffi::OsString,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Model {
    router: Option<String>,
    provider: String,
    model: String,
    reasoning: String,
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

    fn label(&self) -> &'static str {
        match self {
            Self::Error => "❌ ERROR",
            Self::MissingContext => "⚠️ MISSING CONTEXT",
            Self::Review => "👀 REVIEW",
            Self::Ok => "✅ OK",
        }
    }
}

impl Model {
    fn parse(value: &str) -> Result<Self> {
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

    fn short_name(&self) -> &str {
        self.model.rsplit('/').next().unwrap_or(&self.model)
    }

    fn call(&self, prompt: &str) -> Result<String> {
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

struct CommandLog {
    file: File,
}

impl CommandLog {
    fn open() -> Result<Self> {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        let path =
            PathBuf::from(home).join("github.com/loicbourgois/gravitle/logs/commands/review.log");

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

fn render_prompt(template: &str, replacements: &[(&str, &str)]) -> String {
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

fn strings(document: &Value, field: &str, required: bool) -> Result<Vec<String>> {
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
                        .ok_or_else(|| format!("{field} entries must be nonempty strings").into())
                })
                .collect()
        })
}

fn appended_path(path: &Path, suffix: &str) -> PathBuf {
    let mut result: OsString = path.as_os_str().to_owned();
    result.push(suffix);
    PathBuf::from(result)
}

fn generate(path: &Path, log: &mut CommandLog) -> Result<()> {
    log.message(&format!("[start] g review {}", display_path(path)))?;

    let document: Value = serde_yaml::from_str(&fs::read_to_string(path)?)?;
    if !document.is_object() {
        return Err("WIP YAML must be a mapping".into());
    }

    let models = strings(&document, "models", true)?
        .iter()
        .map(|value| Model::parse(value))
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

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut sections = Vec::new();

    for (field, placeholder) in [
        ("references", "{files_references}"),
        ("specifications", "{files_specifications}"),
        ("implementation", "{files_implementation}"),
        ("logs", "{files_logs}"),
    ] {
        let mut section = String::new();

        for input in strings(&document, field, false)? {
            let source = input_path(base, &input);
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

        sections.push((placeholder, section));
    }

    let rules = strings(&document, "rules", false)?.join("\n");
    let mut replacements: Vec<(&str, &str)> = sections
        .iter()
        .map(|(placeholder, contents)| (*placeholder, contents.as_str()))
        .collect();

    replacements.push(("{rules}", rules.as_str()));

    let prompt = render_prompt(include_str!("prompt.md"), &replacements);
    let prompt_path = appended_path(path, ".rp.md");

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
                let response_path = appended_path(path, &format!(".rr.{}.md", model.short_name()));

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
                        status.label(),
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

fn input_path(base: &Path, input: &str) -> PathBuf {
    base.join(input.strip_prefix("file://").unwrap_or(input))
}

fn display_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME") {
        if let Ok(relative) = path.strip_prefix(Path::new(&home)) {
            return format!("~/{}", relative.display());
        }
    }

    path.display().to_string()
}
```

## file://./../../../../../gravitle/cli/src/commands/mod.rs

### Register the review module

```rust
pub mod code;
pub mod review;
```

## file://./../../../../../gravitle/cli/src/main.rs

### Update review command help for WIP input

```rust
#[derive(Subcommand)]
enum Commands {
    /// Generate implementation responses from a WIP YAML file.
    Code {
        /// WIP YAML path; input paths resolve beside this file.
        path: String,
    },
    /// Generate shell completions; defaults to Zsh.
    Completions {
        #[arg(value_enum, default_value = "zsh")]
        shell: CompletionShell,
    },
    /// Start development services and CLI watching in the background.
    Dev,
    /// Format the CLI Rust source with cargo fmt.
    Format,
    /// Run the project's scripts/front.sh.
    Front,
    /// Generate review responses from a WIP YAML file.
    Review {
        /// WIP YAML path; input paths resolve beside this file.
        #[arg(value_name = "PATH")]
        specification: String,
    },
    /// Run CLI tests; defaults to both Rust and Python.
    Test {
        #[arg(value_enum, default_value = "all")]
        suite: TestSuite,
    },
    /// Generate todo improvement proposals from a YAML specification.
    Todo {
        /// YAML specification; relative file references resolve beside this file.
        spec_file: String,
    },
    /// Run the project's scripts/up.sh.
    Up,
}
```

### Dispatch to the new review implementation

```rust
fn run_review(specification: &str) -> ExitCode {
    commands::review::run(specification)
}
```

# Status

REVIEW