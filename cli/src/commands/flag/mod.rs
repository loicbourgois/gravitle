use super::appended_path as output_path;
use crate::{
    logging::{self, FileCommandLog as CommandLog, ResponseStatus, display_path},
    openrouter,
};
use serde::Deserialize;
use std::{
    collections::HashSet,
    error::Error,
    fs,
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

        if [provider, vendor, name, reasoning]
            .into_iter()
            .any(|part| part.is_empty())
        {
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
    fn parse_all(values: &[String]) -> Result<Vec<Self>, Box<dyn Error>> {
        if values.is_empty() {
            return Err("The WIP file must configure at least one model".into());
        }

        let models = values
            .iter()
            .map(|value| Self::parse(value))
            .collect::<Result<Vec<_>, _>>()?;

        let mut names = HashSet::new();
        for model in &models {
            if !names.insert(&model.short) {
                return Err(format!("Duplicate model output name: {}", model.short).into());
            }
        }

        Ok(models)
    }
}

pub fn run(path: &str) -> ExitCode {
    let mut log = match CommandLog::open("flag") {
        Ok(log) => log,
        Err(error) => return report_failure(error.as_ref(), None),
    };

    match flag(Path::new(path), &mut log) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_failure(error.as_ref(), Some(&mut log)),
    }
}

fn report_failure(error: &dyn Error, log: Option<&mut CommandLog>) -> ExitCode {
    let message = format!("[ end ] failure: {error}");
    logging::record(&message);

    super::report_failure(&message, log)
}

fn flag(path: &Path, log: &mut CommandLog) -> Result<(), Box<dyn Error>> {
    log.message(&format!("[start] g flag {}", display_path(path)))?;

    let contents = fs::read_to_string(path)
        .map_err(|error| format!("Could not read {}: {error}", display_path(path)))?;
    let wip: Wip = serde_yaml::from_str(&contents)
        .map_err(|error| format!("Could not parse {}: {error}", display_path(path)))?;

    let models = Model::parse_all(&wip.models)?;

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let prompt = render_prompt(base, &wip)?;
    let prompt_path = output_path(path, ".fp.md");

    fs::write(&prompt_path, &prompt)
        .map_err(|error| format!("Could not write {}: {error}", display_path(&prompt_path)))?;
    log.message(&format!("[ wip ] writing {}", display_path(&prompt_path)))?;

    let api_key = openrouter::openrouter_api_key()?;
    generate_responses(path, &models, &api_key, &prompt, log)?;

    log.message("[ end ] success")?;
    Ok(())
}

fn generate_responses(
    path: &Path,
    models: &[Model],
    api_key: &str,
    prompt: &str,
    log: &mut CommandLog,
) -> Result<(), Box<dyn Error>> {
    std::thread::scope(|scope| -> Result<(), Box<dyn Error>> {
        let mut workers = Vec::with_capacity(models.len());

        for model in models {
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
    })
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

    let response_path = output_path(path, &format!(".fr.{}.md", model.short));

    super::write_response(response_path, &response)
}

fn render_prompt(base: &Path, wip: &Wip) -> Result<String, Box<dyn Error>> {
    let references = render_files(base, &wip.references)?;
    let specifications = render_files(base, &wip.specifications)?;
    let rules = render_rules(base, &wip.rules)?;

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

fn render_rules(base: &Path, rules: &[String]) -> Result<String, Box<dyn Error>> {
    let sections = rules
        .iter()
        .map(|rule| {
            if rule.starts_with("file://") {
                render_file(base, rule)
            } else {
                Ok(rule.clone())
            }
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;

    Ok(sections.join("\n\n"))
}

fn render_files(base: &Path, entries: &[String]) -> Result<String, Box<dyn Error>> {
    let sections = entries
        .iter()
        .map(|entry| render_file(base, entry))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(sections.join("\n\n"))
}

fn render_file(base: &Path, entry: &str) -> Result<String, Box<dyn Error>> {
    let input = entry.strip_prefix("file://").unwrap_or(entry);
    let path = base.join(input);
    let contents = fs::read_to_string(&path)
        .map_err(|error| format!("Could not read {}: {error}", display_path(&path)))?;

    let fence = super::markdown_fence(&contents);

    Ok(format!("## file://{input}\n\n{fence}\n{contents}\n{fence}"))
}
