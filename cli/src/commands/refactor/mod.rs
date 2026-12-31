use super::{generate_responses, load_implementation_prompt, strings, write_prompt};
use crate::{
    logging::{FileCommandLog, display_path},
    openrouter::Model,
};
use std::{error::Error, path::Path, process::ExitCode};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn run(path: &str) -> ExitCode {
    super::run_response_command("refactor", path, generate)
}

fn generate(path: &Path, log: &mut FileCommandLog) -> Result<()> {
    log.message(&format!("[start] g refactor {}", display_path(path)))?;

    let document = super::load_wip_document(path)?;
    let models = Model::parse_all(&strings(&document, "models", true)?)?;

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let prompt = load_implementation_prompt(base, &document, include_str!("prompt.md"))?;
    write_prompt(path, ".rfp.md", &prompt, log)?;

    generate_responses(path, &models, &prompt, log, |path, model, prompt| {
        super::generate_model_response(path, model, prompt, ".rfr.")
    })?;

    log.message("[ end ] success")?;
    Ok(())
}
