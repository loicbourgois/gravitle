use crate::logging::{FileCommandLog, display_path};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
struct Config {
    commands: Vec<CommandConfig>,
}

#[derive(Deserialize)]
struct CommandConfig {
    command: String,
    response: String,
}

pub fn run(dry_run: bool) -> ExitCode {
    let mut log = match FileCommandLog::open("cleanup") {
        Ok(log) => log,
        Err(error) => {
            return super::report_failure(&format!("[ end ] failure: {error}"), None);
        }
    };

    let result = (|| -> Result<()> {
        log.message(&format!("[start] {}", format_invocation(dry_run)))?;

        for path in plan()? {
            let action = if dry_run {
                "would delete"
            } else {
                fs::remove_file(&path)?;
                "deleted"
            };

            log.message(&format!("[ wip ] {action} {}", display_path(&path)))?;
        }

        log.message("[ end ] success")?;
        Ok(())
    })();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => super::report_failure(&format!("[ end ] failure: {error}"), Some(&mut log)),
    }
}

pub(crate) fn format_invocation(dry_run: bool) -> String {
    if dry_run {
        "g cleanup --dry-run".to_owned()
    } else {
        "g cleanup".to_owned()
    }
}

fn plan() -> Result<BTreeSet<PathBuf>> {
    let project = crate::project_directory().ok_or("HOME is not set")?;
    let config: Config =
        serde_yaml::from_str(&fs::read_to_string(project.join("cli/src/config.yml"))?)?;

    let mut wips = Vec::new();
    collect_wip_files(&project.join("wip"), &mut wips)?;
    wips.sort();

    let mut expected = BTreeSet::new();
    let mut obsolete = BTreeSet::new();

    // Finish planning before listing or deleting any candidates.
    for path in wips {
        let (responses, candidates) = plan_wip_responses(&path, &config)?;
        expected.extend(responses);
        obsolete.extend(candidates);
    }

    obsolete.retain(|path| !expected.contains(path));

    Ok(obsolete)
}

fn plan_wip_responses(path: &Path, config: &Config) -> Result<(BTreeSet<PathBuf>, Vec<PathBuf>)> {
    let document = super::load_wip_document(path)?;
    let enabled = enabled_commands(&document, config)?;

    let models = if enabled.is_empty() {
        Vec::new()
    } else {
        super::strings(&document, "models", true)?
    };

    let mut expected = BTreeSet::new();
    let mut prefixes = Vec::new();

    for definition in &config.commands {
        let prefix = super::appended_path(path, &definition.response);
        prefixes.push(
            prefix
                .file_name()
                .ok_or("WIP path has no filename")?
                .to_os_string(),
        );

        if !enabled.contains(definition.command.as_str()) {
            continue;
        }

        let mut names = BTreeSet::new();

        for route in &models {
            let short = model_short_name(route, &definition.command)?;

            if !names.insert(short) {
                return Err(format!(
                    "{}: models have colliding response filenames: {short}",
                    definition.command
                )
                .into());
            }

            expected.insert(super::appended_path(
                path,
                &format!("{}{short}.md", definition.response),
            ));
        }
    }

    let candidates = find_response_candidates(path, &prefixes)?;

    Ok((expected, candidates))
}

fn find_response_candidates(
    path: &Path,
    prefixes: &[std::ffi::OsString],
) -> io::Result<Vec<PathBuf>> {
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut candidates = Vec::new();

    for entry in fs::read_dir(base)? {
        let entry = entry?;
        let kind = entry.file_type()?;

        if !kind.is_file() && !kind.is_symlink() {
            continue;
        }

        let name = entry.file_name();
        let is_response = prefixes.iter().any(|prefix| {
            name.as_encoded_bytes()
                .strip_prefix(prefix.as_encoded_bytes())
                .and_then(|suffix| suffix.strip_suffix(b".md"))
                .is_some_and(|model| !model.is_empty())
        });

        if is_response {
            candidates.push(entry.path());
        }
    }

    Ok(candidates)
}

fn enabled_commands<'config>(
    document: &serde_json::Value,
    config: &'config Config,
) -> Result<BTreeSet<&'config str>> {
    let ignored = match document.get("ignore") {
        None => None,
        Some(serde_json::Value::Object(ignored)) => Some(ignored),
        Some(_) => return Err("ignore must be a mapping".into()),
    };

    let mut enabled = BTreeSet::new();

    for definition in &config.commands {
        if !matches!(definition.command.as_str(), "flag" | "code" | "refactor") {
            continue;
        }

        match ignored.and_then(|ignored| ignored.get(&definition.command)) {
            None | Some(serde_json::Value::Bool(false)) => {
                enabled.insert(definition.command.as_str());
            }
            Some(serde_json::Value::Bool(true)) => {}
            Some(_) => {
                return Err(format!("ignore.{} must be a boolean", definition.command).into());
            }
        }
    }

    Ok(enabled)
}

fn collect_wip_files(directory: &Path, paths: &mut Vec<PathBuf>) -> io::Result<()> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };

    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();

        if kind.is_dir() {
            collect_wip_files(&path, paths)?;
        } else if kind.is_file()
            && matches!(
                path.extension().and_then(|extension| extension.to_str()),
                Some("yml" | "yaml")
            )
        {
            paths.push(path);
        }
    }

    Ok(())
}

fn model_short_name<'route>(route: &'route str, command: &str) -> Result<&'route str> {
    let parts: Vec<_> = route.split('/').collect();

    if parts.iter().any(|part| {
        part.is_empty()
            || matches!(*part, "." | "..")
            || !part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
    }) {
        return Err(format!("Invalid model route: {route}").into());
    }

    match parts.as_slice() {
        ["openrouter", _, _, model, _] => Ok(*model),
        ["openai", model, _] if command != "flag" => Ok(*model),
        _ => Err(format!("Unsupported {command} model route: {route}").into()),
    }
}
