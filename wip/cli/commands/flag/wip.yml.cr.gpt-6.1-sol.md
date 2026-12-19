# Reasoning

The flag command already generates the specified prompt and response files, but lacks the required lifecycle logging. Add a dedicated, truncated-per-run log with UTC timestamps, terminal output, and anonymized home paths on disk.

# Executive summary

- Log start, prompt writes, model requests, response writes, and completion.
- Preserve existing prompt generation and model behavior.

# Updates

## file://./../../../../../gravitle/cli/src/commands/flag/mod.rs

### Expand standard-library imports

```rust
use std::{
    collections::HashSet,
    error::Error,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
```

### Add command logging and formatting helpers

```rust
struct CommandLog {
    file: File,
}

impl CommandLog {
    fn open() -> Result<Self, Box<dyn Error>> {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        let path =
            PathBuf::from(home).join("github.com/loicbourgois/gravitle/logs/commands/flag.log");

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

### Log the flag lifecycle and failures

```rust
pub fn run(path: &str) -> ExitCode {
    let mut log = match CommandLog::open() {
        Ok(log) => log,
        Err(error) => {
            let message = format!("[ end ] failure: {error}");
            logging::record(&message);
            eprintln!("{}", timestamped_message(&message));
            return ExitCode::FAILURE;
        }
    };

    match flag(Path::new(path), &mut log) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let message = format!("[ end ] failure: {error}");
            logging::record(&message);
            if log.message(&message).is_err() {
                eprintln!("{}", timestamped_message(&message));
            }
            ExitCode::FAILURE
        }
    }
}

fn flag(path: &Path, log: &mut CommandLog) -> Result<(), Box<dyn Error>> {
    log.message(&format!("[start] g flag {}", display_path(path)))?;

    let contents = fs::read_to_string(path)
        .map_err(|error| format!("Could not read {}: {error}", display_path(path)))?;
    let wip: Wip = serde_yaml::from_str(&contents)
        .map_err(|error| format!("Could not parse {}: {error}", display_path(path)))?;

    if wip.models.is_empty() {
        return Err("The WIP file must configure at least one model".into());
    }

    let models = wip
        .models
        .iter()
        .map(|model| Model::parse(model))
        .collect::<Result<Vec<_>, _>>()?;

    let mut names = HashSet::new();
    for model in &models {
        if !names.insert(&model.short) {
            return Err(format!("Duplicate model output name: {}", model.short).into());
        }
    }

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let prompt = render_prompt(base, &wip)?;
    let prompt_path = output_path(path, ".fp.md");

    fs::write(&prompt_path, &prompt).map_err(|error| {
        format!("Could not write {}: {error}", display_path(&prompt_path))
    })?;
    log.message(&format!("[ wip ] writing {}", display_path(&prompt_path)))?;

    let api_key = openrouter::openrouter_api_key()?;

    for model in &models {
        log.message(&format!(
            "[ wip ] asking openrouter/{}/{}/{}",
            model.provider, model.name, model.reasoning
        ))?;

        let response = openrouter::call_openrouter_routed(
            &api_key,
            &model.provider,
            &model.name,
            &model.reasoning,
            &prompt,
        )
        .map_err(|error| format!("Request for {} failed: {error}", model.short))?;

        let response_path = output_path(path, &format!(".fr.{}.md", model.short));
        fs::write(&response_path, response).map_err(|error| {
            format!("Could not write {}: {error}", display_path(&response_path))
        })?;
        log.message(&format!(
            "[ wip ] ✅ {}",
            display_path(&response_path)
        ))?;
    }

    log.message("[ end ] success")?;
    Ok(())
}
```

# Status

REVIEW