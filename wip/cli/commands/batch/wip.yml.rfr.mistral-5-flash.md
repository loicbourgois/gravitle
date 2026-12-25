# Reasoning
Consolidate only exact duplicates: the three identical `Model` implementations, four identical YAML list parsers, and three identical path/prompt helpers. Command-specific response statuses and worker loops remain local because their padding, error types, and failure logging differ. No explicit refactoring TODO markers were present.

# Executive summary
- Centralize shared command parsing and model HTTP logic without changing call sites or external interfaces.
- Reuse `logging::display_path` in `flag` and consolidate standard-library imports.
- Static review only; the code was not executed.

# Updates

## file://./../../../../../gravitle/cli/src/commands/mod.rs

### Add crate-internal shared command helpers
Replace the module-declaration-only file with:

````rust
pub mod batch;
pub mod code;
pub mod code_review;
pub mod flag;
pub mod refactor;
pub mod review;
pub mod status;
pub mod todo;

pub(crate) mod shared {
    use serde_json::{Value, json};
    use std::{
        error::Error,
        ffi::OsString,
        path::{Path, PathBuf},
        time::Duration,
    };

    #[derive(Debug, PartialEq, Eq)]
    pub(crate) struct Model {
        pub(crate) router: Option<String>,
        pub(crate) provider: String,
        pub(crate) model: String,
        pub(crate) reasoning: String,
    }

    impl Model {
        pub(crate) fn parse(value: &str) -> Result<Self, Box<dyn Error>> {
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

        pub(crate) fn short_name(&self) -> &str {
            self.model.rsplit('/').next().unwrap_or(&self.model)
        }

        pub(crate) fn call(&self, prompt: &str) -> Result<String, Box<dyn Error>> {
            if self.router.as_deref() == Some("openrouter") {
                return crate::openrouter::call_openrouter_routed(
                    &crate::openrouter::openrouter_api_key()?,
                    &self.provider,
                    &self.model,
                    &self.reasoning,
                    prompt,
                );
            }

            let key =
                std::env::var("OPENAI_API_KEY").map_err(|_| "OPENAI_API_KEY is not set")?;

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
    ) -> Result<Vec<String>, Box<dyn Error>> {
        let Some(value) = document.get(field) else {
            return if required {
                Err(format!("Missing YAML field: {field}").into())
            } else {
                Ok(Vec::new())
            };
        };

        let values = value
            .as_array()
            .ok_or_else(|| format!("{field} must be a list"))?;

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
    }

    pub(crate) fn appended_path(path: &Path, suffix: &str) -> PathBuf {
        let mut result: OsString = path.as_os_str().to_owned();
        result.push(suffix);
        PathBuf::from(result)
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
}
````

## file://./../../../../../gravitle/cli/src/commands/batch/mod.rs

### Reuse the shared YAML list parser
Replace the imports with:

````rust
use super::shared::strings;
use crate::logging::{self, CommandLog};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs::{self, File},
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode, ExitStatus, Stdio},
    thread,
    time::{Duration, SystemTime},
};
````

Delete the local `strings` function. Retain `model_short_name`; all `strings` call sites remain unchanged.

## file://./../../../../../gravitle/cli/src/commands/code/mod.rs

### Reuse shared model and prompt helpers
Replace the imports with:

````rust
use super::shared::{Model, appended_path, render_prompt, strings};
use crate::logging::{self, display_path};
use serde_json::Value;
use std::{
    collections::HashSet,
    error::Error,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};
````

Delete the local `Model` struct, `impl Model`, `strings`, `appended_path`, and `render_prompt`. All remaining call sites stay unchanged.

## file://./../../../../../gravitle/cli/src/commands/review/mod.rs

### Reuse shared model and prompt helpers
Replace the imports with:

````rust
use super::shared::{Model, appended_path, render_prompt, strings};
use crate::logging::{self, display_path};
use serde_json::Value;
use std::{
    collections::HashSet,
    error::Error,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};
````

Delete the local `Model` struct, `impl Model`, `strings`, `appended_path`, and `render_prompt`. All remaining call sites stay unchanged.

## file://./../../../../../gravitle/cli/src/commands/refactor/mod.rs

### Reuse shared model and prompt helpers
Replace the imports with:

````rust
use super::shared::{Model, appended_path, render_prompt, strings};
use crate::logging::CommandLog;
use serde_json::Value;
use std::{
    collections::HashSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};
````

Delete the local `Model` struct, `impl Model`, `strings`, `appended_path`, and `render_prompt`. All remaining call sites stay unchanged.

## file://./../../../../../gravitle/cli/src/commands/flag/mod.rs

### Reuse the existing logging path formatter
Replace the first import with:

````rust
use crate::{
    logging::{self, display_path},
    openrouter,
};
````

Delete the local `display_path` function. Its implementation is identical to `logging::display_path`, and all call sites remain unchanged.

## file://./../../../../../gravitle/cli/src/main.rs

### Consolidate standard-library imports
Replace both existing `use std::{...}` blocks with:

````rust
use std::{
    env,
    io::{self, BufReader},
    path::PathBuf,
    process::{Command, ExitCode, ExitStatus, Stdio},
    thread,
};
````

# Status
REVIEW