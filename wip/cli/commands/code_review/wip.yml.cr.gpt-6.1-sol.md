# Reasoning

Review inputs, CLI routing, and output filenames already match the specifications. Logging does not: it uses the shared terminal log instead of a replace-on-run command log and lacks the required lifecycle messages and timestamp format.

Update only the review command, following the read-only `code` implementation’s logging and response-status conventions.


# Executive summary

- Write each review run to `logs/commands/code_review.log`, replacing previous contents.
- Timestamp terminal and disk messages; anonymize home paths on disk.
- Log progress, response statuses, and final success or failure.


# Updates


## file://./../../../../../gravitle/cli/src/commands/code_review/mod.rs


### Replace standard-library imports

```rust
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
```


### Add response-status handling and command-local logging

```rust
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
            PathBuf::from(home).join("github.com/loicbourgois/gravitle/logs/commands/code_review.log");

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
```


### Replace `run` to initialize logging and report failures

```rust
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
```


### Replace `generate` to log lifecycle, requests, and response statuses

```rust
fn generate(path: &Path, log: &mut CommandLog) -> Result<()> {
    log.message(&format!("[start] g code review {}", display_path(path)))?;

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
                display_path(&source)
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
                let response_path = appended_path(path, &format!(".crr.{}.md", model.short_name()));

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
```


# Status

REVIEW