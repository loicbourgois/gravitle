use super::{load_implementation_prompt, strings, write_prompt};
use crate::{
    logging::{FileCommandLog as CommandLog, ResponseStatus, display_path},
    openrouter::Model,
};
use std::{
    error::Error,
    path::{Path, PathBuf},
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn run(path: &str) -> ExitCode {
    let mut log = match CommandLog::open("code_review") {
        Ok(log) => log,
        Err(error) => return report_failure(error.as_ref(), None),
    };

    match generate(Path::new(path), &mut log) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_failure(error.as_ref(), Some(&mut log)),
    }
}

fn report_failure(error: &dyn Error, log: Option<&mut CommandLog>) -> ExitCode {
    super::report_failure(&format!("[ end ] failure: {error}"), log)
}

fn generate(path: &Path, log: &mut CommandLog) -> Result<()> {
    log.message(&format!("[start] g code review {}", display_path(path)))?;

    let document = super::load_wip_document(path)?;
    let models = Model::parse_all(&strings(&document, "models", true)?)?;

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let prompt = load_implementation_prompt(base, &document, include_str!("prompt.md"))?;
    write_prompt(path, ".crp.md", &prompt, log)?;

    generate_responses(path, &models, &prompt, log)?;

    log.message("[ end ] success")?;
    Ok(())
}

fn generate_response(
    path: &Path,
    model: &Model,
    prompt: &str,
) -> std::result::Result<(PathBuf, ResponseStatus), String> {
    super::generate_model_response(path, model, prompt, ".crr.")
}

fn generate_responses(
    path: &Path,
    models: &[Model],
    prompt: &str,
    log: &mut CommandLog,
) -> Result<()> {
    std::thread::scope(|scope| -> Result<()> {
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
    })
}
