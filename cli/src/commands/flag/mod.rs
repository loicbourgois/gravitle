use crate::{logging, openrouter};
use serde::Deserialize;
use std::{
    collections::HashSet,
    error::Error,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Deserialize)]
struct Wip {
    models: Vec<String>,
    #[serde(default)]
    references: Vec<String>,
    #[serde(default)]
    specifications: Vec<String>,
    #[serde(default)]
    rules: Vec<String>,
}

struct CommandLog {
    file: File,
}

impl CommandLog {
    fn open() -> Result<Self, Box<dyn Error>> {
        Ok(Self {
            file: logging::open_command_log_file("flag")?,
        })
    }

    fn message(&mut self, message: &str) -> io::Result<()> {
        logging::write_command_log_message(&mut self.file, message)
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

fn timestamped_message(message: &str) -> String {
    logging::CommandLog::timestamped_message(message)
}

fn display_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME") {
        if let Ok(relative) = path.strip_prefix(Path::new(&home)) {
            return format!("~/{}", relative.display());
        }
    }

    path.display().to_string()
}

struct Model {
    provider: String,
    name: String,
    reasoning: String,
    short: String,
}

impl Model {
    fn parse(value: &str) -> Result<Self, Box<dyn Error>> {
        let parts: Vec<_> = value.split('/').collect();
        let ["openrouter", provider, vendor, name, reasoning] = parts.as_slice() else {
            return Err(format!(
                "Invalid model {value:?}; expected openrouter/provider/vendor/model/reasoning"
            )
            .into());
        };

        if parts[1..].iter().any(|part| part.is_empty()) {
            return Err(format!("Model components cannot be empty: {value:?}").into());
        }

        let short = name
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                    character
                } else {
                    '_'
                }
            })
            .collect();

        Ok(Self {
            provider: provider.to_string(),
            name: format!("{vendor}/{name}"),
            reasoning: reasoning.to_string(),
            short,
        })
    }
}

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

    fs::write(&prompt_path, &prompt)
        .map_err(|error| format!("Could not write {}: {error}", display_path(&prompt_path)))?;
    log.message(&format!("[ wip ] writing {}", display_path(&prompt_path)))?;

    let api_key = openrouter::openrouter_api_key()?;

    std::thread::scope(|scope| -> Result<(), Box<dyn Error>> {
        let mut workers = Vec::with_capacity(models.len());
        let api_key = api_key.as_str();
        let prompt = prompt.as_str();

        for model in &models {
            log.message(&format!(
                "[ wip ] asking openrouter/{}/{}/{}",
                model.provider, model.name, model.reasoning
            ))?;

            let worker = scope.spawn(move || generate_response(path, model, api_key, prompt));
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
                            model.short
                        ));
                    }
                }
                Err(error) => {
                    let failure = format!("{}: {error}", model.short);
                    log.message(&format!(
                        "[ wip ] {} {failure}",
                        ResponseStatus::Error.symbol()
                    ))?;
                    failures.push(failure);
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

fn generate_response(
    path: &Path,
    model: &Model,
    api_key: &str,
    prompt: &str,
) -> Result<(PathBuf, ResponseStatus), String> {
    let response = openrouter::call_openrouter_routed(
        api_key,
        &model.provider,
        &model.name,
        &model.reasoning,
        prompt,
    )
    .map_err(|error| error.to_string())?;

    let status = ResponseStatus::parse(&response);
    let response_path = output_path(path, &format!(".fr.{}.md", model.short));

    fs::write(&response_path, response)
        .map_err(|error| format!("Could not write {}: {error}", display_path(&response_path)))?;

    Ok((response_path, status))
}

fn render_prompt(base: &Path, wip: &Wip) -> Result<String, Box<dyn Error>> {
    let references = render_files(base, &wip.references)?;
    let specifications = render_files(base, &wip.specifications)?;
    let rules = wip
        .rules
        .iter()
        .map(|rule| {
            if rule.starts_with("file://") {
                render_file(base, rule)
            } else {
                Ok(rule.clone())
            }
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?
        .join("\n\n");

    // Substitute template lines only, leaving supplied file contents unchanged.
    let prompt = include_str!("prompt.md")
        .lines()
        .map(|line| match line {
            "{files_references}" => references.as_str(),
            "{files_specifications}" => specifications.as_str(),
            "{rules}" => rules.as_str(),
            _ => line,
        })
        .collect::<Vec<_>>()
        .join("\n");

    Ok(format!("{prompt}\n"))
}

fn render_files(base: &Path, entries: &[String]) -> Result<String, Box<dyn Error>> {
    let sections = entries
        .iter()
        .map(|entry| render_file(base, entry))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(sections.join("\n\n"))
}

fn render_file(base: &Path, entry: &str) -> Result<String, Box<dyn Error>> {
    let path = base.join(entry.strip_prefix("file://").unwrap_or(entry));
    let contents = fs::read_to_string(&path)
        .map_err(|error| format!("Could not read {}: {error}", display_path(&path)))?;

    let heading = if entry.starts_with("file://") {
        entry.to_owned()
    } else {
        format!("file://{entry}")
    };

    let longest_backticks = contents
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat((longest_backticks + 1).max(3));

    Ok(format!("## {heading}\n\n{fence}\n{contents}\n{fence}"))
}

fn output_path(path: &Path, suffix: &str) -> PathBuf {
    let mut output = path.as_os_str().to_os_string();
    output.push(suffix);
    PathBuf::from(output)
}
