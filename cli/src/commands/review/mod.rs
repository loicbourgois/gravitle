use crate::{
    logging::{FileCommandLog as CommandLog, display_path},
    openrouter::Model,
};
use std::{error::Error, path::Path, process::ExitCode};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn run(path: &str) -> ExitCode {
    super::run_response_command("review", path, generate)
}

fn generate(path: &Path, log: &mut CommandLog) -> Result<()> {
    log.message(&format!("[start] g review {}", display_path(path)))?;

    let document = super::load_wip_document(path)?;
    let models = Model::parse_all(&super::strings(&document, "models", true)?)?;

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let prompt = super::load_context_prompt(base, &document, include_str!("prompt.md"))?;

    super::write_prompt(path, ".rp.md", &prompt, log)?;
    super::generate_responses(path, &models, &prompt, log, |path, model, prompt| {
        super::generate_model_response(path, model, prompt, ".rr.")
    })?;

    log.message("[ end ] success")?;
    Ok(())
}
