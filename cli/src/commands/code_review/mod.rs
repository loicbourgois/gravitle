use serde_json::{Value, json};
use std::{
    collections::HashSet,
    error::Error,
    ffi::OsString,
    fs,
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

fn generate(path: &Path) -> Result<()> {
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

    let inputs = strings(&document, "implementation", true)?;
    if inputs.is_empty() {
        return Err("implementation must contain at least one file".into());
    }

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut implementation = String::new();

    for input in inputs {
        let source = base.join(input.strip_prefix("file://").unwrap_or(&input));
        let contents = fs::read_to_string(&source).map_err(|error| {
            format!(
                "Could not read implementation input {input:?} (resolved to {}): {error}",
                source.display()
            )
        })?;

        let fence = "`".repeat(
            contents
                .split(|character| character != '`')
                .map(str::len)
                .max()
                .unwrap_or(0)
                .max(2)
                + 1,
        );

        implementation.push_str(&format!(
            "## implementation: {input}\n\n{fence}\n{contents}\n{fence}\n\n"
        ));
    }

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