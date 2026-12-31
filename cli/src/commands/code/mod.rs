#[cfg(test)]
mod tests;

use crate::{
    logging::{FileCommandLog as CommandLog, display_path},
    openrouter::Model,
};
use serde_json::Value;
use std::{error::Error, path::Path, process::ExitCode};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn run(path: &str) -> ExitCode {
    super::run_response_command("code", path, generate)
}

fn load_prompt(base: &Path, document: &Value) -> Result<String> {
    super::load_context_prompt(base, document, include_str!("prompt.md"))
}

fn generate(path: &Path, log: &mut CommandLog) -> Result<()> {
    log.message(&format!("[start] g code {}", display_path(path)))?;

    let document = super::load_wip_document(path)?;
    let models = Model::parse_all(&super::strings(&document, "models", true)?)?;

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let prompt = load_prompt(base, &document)?;
    super::write_prompt(path, ".cp.md", &prompt, log)?;

    super::generate_responses(path, &models, &prompt, log, |path, model, prompt| {
        super::generate_model_response(path, model, prompt, ".cr.")
    })?;

    log.message("[ end ] success")?;
    Ok(())
}
