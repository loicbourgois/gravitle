pub mod batch;
pub mod cleanup;
pub mod code;
pub mod code_review;
pub mod flag;
pub mod refactor;
pub mod review;
pub mod status;
pub mod todo;

use crate::{
    logging::{FileCommandLog, ResponseStatus, display_path},
    openrouter::Model,
};
use serde_json::Value;
use std::{
    error::Error,
    path::{Path, PathBuf},
    process::ExitCode,
};

type ResponseGenerator = fn(&Path, &Model, &str) -> Result<(PathBuf, ResponseStatus), String>;

type CommandGenerator = fn(&Path, &mut FileCommandLog) -> Result<(), Box<dyn Error>>;

pub(super) fn report_failure(message: &str, log: Option<&mut FileCommandLog>) -> ExitCode {
    if log.is_none_or(|log| log.message(message).is_err()) {
        eprintln!("{}", crate::logging::timestamped_message(message));
    }

    ExitCode::FAILURE
}

pub(super) fn report_response_failure(
    error: &dyn Error,
    log: Option<&mut FileCommandLog>,
) -> ExitCode {
    let message = format!(
        "[ end ] {} failure: {error}",
        ResponseStatus::Error.padded_symbol()
    );

    report_failure(&message, log)
}

pub(super) fn run_response_command(
    command: &str,
    path: &str,
    generate: CommandGenerator,
) -> ExitCode {
    let mut log = match FileCommandLog::open(command) {
        Ok(log) => log,
        Err(error) => return report_response_failure(error.as_ref(), None),
    };

    match generate(Path::new(path), &mut log) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_response_failure(error.as_ref(), Some(&mut log)),
    }
}

pub(super) fn generate_responses(
    path: &Path,
    models: &[Model],
    prompt: &str,
    log: &mut FileCommandLog,
    generate_response: ResponseGenerator,
) -> Result<(), Box<dyn Error>> {
    std::thread::scope(|scope| -> Result<(), Box<dyn Error>> {
        let mut workers = Vec::with_capacity(models.len());

        for model in models {
            log.message(&format!("[ wip ] asking {}", model.route()))?;

            let worker = scope.spawn(move || generate_response(path, model, prompt));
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
                        status.padded_symbol(),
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
                    let failure = format!("{}: {error}", model.short_name());
                    log.message(&format!(
                        "[ wip ] {} {failure}",
                        ResponseStatus::Error.padded_symbol()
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

pub(super) fn strings(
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

pub(super) fn load_file_section(
    base: &Path,
    field: &str,
    inputs: &[String],
) -> Result<String, Box<dyn Error>> {
    let mut section = String::new();

    for input in inputs {
        let source = base.join(input.strip_prefix("file://").unwrap_or(input));
        let contents = std::fs::read_to_string(&source).map_err(|error| {
            format!(
                "Could not read {field} input {input:?} (resolved to {}): {error}",
                display_path(&source)
            )
        })?;

        let fence = markdown_fence(&contents);

        section.push_str(&format!(
            "## {field}: {input}\n\n{fence}\n{contents}\n{fence}\n\n"
        ));
    }

    Ok(section)
}

pub(super) fn load_implementation_prompt(
    base: &Path,
    document: &Value,
    template: &str,
) -> Result<String, Box<dyn Error>> {
    let inputs = strings(document, "implementation", true)?;
    if inputs.is_empty() {
        return Err("implementation must contain at least one file".into());
    }

    let implementation = load_file_section(base, "implementation", &inputs)?;
    let rules = strings(document, "rules", false)?.join("\n");

    Ok(render_prompt(
        template,
        &[
            ("{files_implementation}", implementation.as_str()),
            ("{rules}", rules.as_str()),
        ],
    ))
}

pub(super) fn appended_path(path: &Path, suffix: &str) -> PathBuf {
    let mut result = path.as_os_str().to_owned();
    result.push(suffix);
    PathBuf::from(result)
}

pub(super) fn write_response(
    response_path: PathBuf,
    response: &str,
) -> Result<(PathBuf, ResponseStatus), String> {
    let status = ResponseStatus::parse(response);

    std::fs::write(&response_path, response)
        .map_err(|error| format!("Could not write {}: {error}", display_path(&response_path)))?;

    Ok((response_path, status))
}

pub(super) fn markdown_fence(contents: &str) -> String {
    let longest_backticks = contents
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);

    "`".repeat(longest_backticks.max(2) + 1)
}

pub(super) fn render_prompt(template: &str, replacements: &[(&str, &str)]) -> String {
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

pub(super) fn load_wip_document(path: &Path) -> Result<Value, Box<dyn Error>> {
    let document: Value = serde_yaml::from_str(&std::fs::read_to_string(path)?)?;

    if !document.is_object() {
        return Err("WIP YAML must be a mapping".into());
    }

    Ok(document)
}

pub(super) fn generate_model_response(
    path: &Path,
    model: &Model,
    prompt: &str,
    response_prefix: &str,
) -> Result<(PathBuf, ResponseStatus), String> {
    let response = model.call(prompt).map_err(|error| error.to_string())?;
    let response_path = appended_path(path, &format!("{response_prefix}{}.md", model.short_name()));

    write_response(response_path, &response)
}

pub(super) fn write_prompt(
    path: &Path,
    suffix: &str,
    prompt: &str,
    log: &mut FileCommandLog,
) -> Result<(), Box<dyn Error>> {
    let prompt_path = appended_path(path, suffix);

    std::fs::write(&prompt_path, prompt)?;
    log.message(&format!("[ wip ] writing {}", display_path(&prompt_path)))?;

    Ok(())
}

pub(super) fn load_context_prompt(
    base: &Path,
    document: &Value,
    template: &str,
) -> Result<String, Box<dyn Error>> {
    let mut owned_replacements = Vec::new();

    for (field, placeholder) in [
        ("references", "{files_references}"),
        ("specifications", "{files_specifications}"),
        ("implementation", "{files_implementation}"),
        ("logs", "{files_logs}"),
    ] {
        let inputs = strings(document, field, false)?;
        let section = load_file_section(base, field, &inputs)?;
        owned_replacements.push((placeholder, section));
    }

    owned_replacements.push(("{rules}", strings(document, "rules", false)?.join("\n")));

    let replacements: Vec<(&str, &str)> = owned_replacements
        .iter()
        .map(|(placeholder, contents)| (*placeholder, contents.as_str()))
        .collect();

    Ok(render_prompt(template, &replacements))
}
