use super::appended_path;
use crate::logging::{CommandLog, ResponseStatus, display_path};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs, io,
    path::{Component, Path, PathBuf},
    process::ExitCode,
    time::SystemTime,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
struct Config {
    commands: Vec<CommandSpec>,
}

#[derive(Deserialize)]
struct CommandSpec {
    command: String,
    response: String,
    inputs: Vec<String>,
}

enum ResponseState {
    Stale(SystemTime),
    Review,
    Ok,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tag {
    Ok,
    Exec,
    Review,
    Repair,
}

impl Tag {
    fn label(self) -> &'static str {
        match self {
            Self::Ok => "  ok  ",
            Self::Exec => " exec ",
            Self::Review => "review",
            Self::Repair => "repair",
        }
    }
}

struct Input {
    path: PathBuf,
    modified: SystemTime,
}

struct Entry {
    tag: Tag,
    path: PathBuf,
    details: Vec<String>,
}

fn inspect_response(
    response: &Path,
    inputs: &BTreeMap<PathBuf, SystemTime>,
) -> std::result::Result<ResponseState, String> {
    let response_modified = fs::metadata(response)
        .and_then(|metadata| {
            if metadata.is_file() {
                metadata.modified()
            } else {
                Err(io::Error::other("response is not a file"))
            }
        })
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                format!("[missing] {}", display_path(response))
            } else {
                format!(
                    "cannot inspect response {}: {error}",
                    display_path(response)
                )
            }
        })?;

    if inputs
        .values()
        .any(|input_modified| *input_modified > response_modified)
    {
        return Ok(ResponseState::Stale(response_modified));
    }

    let contents = fs::read_to_string(response)
        .map_err(|error| format!("cannot read response {}: {error}", display_path(response)))?;

    match ResponseStatus::parse(&contents) {
        ResponseStatus::Review | ResponseStatus::MissingContext => Ok(ResponseState::Review),
        ResponseStatus::Ok => Ok(ResponseState::Ok),
        ResponseStatus::Error => Err(format!(
            "invalid response status: {}",
            display_path(response)
        )),
    }
}

pub fn run(verbose: bool) -> ExitCode {
    let mut log = match CommandLog::open("wip_status") {
        Ok(log) => log,
        Err(error) => {
            eprintln!(
                "{}",
                CommandLog::timestamped_message(&format!("[ end ] failure: {error}"))
            );
            return ExitCode::FAILURE;
        }
    };

    let result = overview(verbose).and_then(|output| {
        if !output.is_empty() {
            log.message(&output)?;
        }
        Ok(())
    });

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let message = format!("[ end ] failure: {error}");
            if log.message(&message).is_err() {
                eprintln!("{}", CommandLog::timestamped_message(&message));
            }
            ExitCode::FAILURE
        }
    }
}

fn overview(verbose: bool) -> Result<String> {
    let root = crate::project_directory()
        .ok_or("HOME is not set")?
        .join("wip");
    let config: Config = serde_yaml::from_str(include_str!("../../config.yml"))?;
    let mut paths = Vec::new();

    collect_wips(&root, &mut paths)?;

    let mut entries = Vec::new();

    for path in paths {
        let groups = match inspect_wip(&path, &config, verbose) {
            Ok(groups) => groups,
            Err(error) => BTreeMap::from([(Tag::Repair, vec![format!("    [invalid] {error}")])]),
        };

        for (tag, details) in groups {
            if verbose || tag != Tag::Ok {
                entries.push(Entry {
                    tag,
                    path: path.clone(),
                    details,
                });
            }
        }
    }

    entries.sort_by(|left, right| {
        left.tag
            .cmp(&right.tag)
            .then_with(|| left.path.cmp(&right.path))
    });

    let mut lines = Vec::new();

    for entry in entries {
        lines.push(format!(
            "[{}] {}",
            entry.tag.label(),
            display_path(&entry.path)
        ));
        lines.extend(entry.details);
    }

    Ok(lines.join("\n"))
}

fn collect_wips(directory: &Path, paths: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;

        if kind.is_dir() {
            collect_wips(&entry.path(), paths)?;
        } else if kind.is_file() && entry.file_name() == "wip.yml" {
            paths.push(entry.path());
        }
    }

    Ok(())
}

fn strings(document: &Value, field: &str, required: bool, issues: &mut Vec<String>) -> Vec<String> {
    let minimum_message = || {
        let noun = if field == "models" { "model" } else { "file" };
        format!("[invalid] `.{field}` must list at least one {noun}")
    };

    let Some(value) = document.get(field) else {
        if required {
            issues.push(minimum_message());
        }
        return Vec::new();
    };

    let Some(values) = value.as_array() else {
        issues.push(format!("[invalid] `.{field}` must be a list"));
        return Vec::new();
    };

    if required && values.is_empty() {
        issues.push(minimum_message());
    }

    let entries: Vec<String> = values
        .iter()
        .filter_map(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
        .collect();

    if entries.len() != values.len() {
        issues.push(format!(
            "[invalid] `.{field}` entries must be nonempty strings"
        ));
    }

    entries
}

fn model_short_name(route: &str) -> Option<&str> {
    let parts: Vec<_> = route.split('/').collect();

    if parts.iter().any(|part| {
        part.is_empty()
            || matches!(*part, "." | "..")
            || !part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
    }) {
        return None;
    }

    match parts.as_slice() {
        ["openrouter", _, _, model, _] | ["openai", model, _] => Some(*model),
        _ => None,
    }
}

fn input_path(base: &Path, entry: &str) -> PathBuf {
    let path = base.join(entry.strip_prefix("file://").unwrap_or(entry));

    if let Ok(canonical) = fs::canonicalize(&path) {
        return canonical;
    }

    let mut normalized = PathBuf::new();

    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(component.as_os_str()),
        }
    }

    normalized
}

fn collect_models(document: &Value, issues: &mut Vec<String>) -> Vec<String> {
    let routes = strings(document, "models", true, issues);
    let mut models = Vec::new();
    let mut output_names = BTreeSet::new();

    for route in routes {
        let Some(short) = model_short_name(&route) else {
            issues.push(format!(
                "[invalid] `.models` contains an unsupported route: {route}"
            ));
            continue;
        };

        if !output_names.insert(short.to_owned()) {
            issues.push(format!(
                "[invalid] `.models` has colliding response filenames: {short}"
            ));
            continue;
        }

        models.push(short.to_owned());
    }

    models
}

fn inspect_input(source: PathBuf, field: &str, issues: &mut Vec<String>) -> Option<Input> {
    let modification_time = match fs::metadata(&source) {
        Ok(metadata) if metadata.is_file() => metadata.modified(),
        Ok(_) => {
            issues.push(format!(
                "[invalid] `.{field}` must reference files: {}",
                display_path(&source)
            ));
            return None;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            issues.push(format!("[missing] {}", display_path(&source)));
            return None;
        }
        Err(error) => Err(error),
    };

    match modification_time {
        Ok(modified) => Some(Input {
            path: source,
            modified,
        }),
        Err(error) => {
            issues.push(format!(
                "[invalid] `.{field}` cannot inspect {}: {error}",
                display_path(&source)
            ));
            None
        }
    }
}

fn collect_inputs(
    base: &Path,
    sections: &BTreeMap<String, Vec<String>>,
    issues: &mut Vec<String>,
) -> BTreeMap<String, Vec<Input>> {
    let excluded: BTreeSet<_> = sections["logs"]
        .iter()
        .map(|entry| input_path(base, entry))
        .collect();

    let mut inputs = BTreeMap::new();

    for (field, values) in sections {
        if field == "logs" {
            continue;
        }

        let mut seen = BTreeSet::new();
        let mut files = Vec::new();

        for value in values {
            if field == "rules" && !value.starts_with("file://") {
                continue;
            }

            let source = input_path(base, value);

            if excluded.contains(&source) || !seen.insert(source.clone()) {
                continue;
            }

            if let Some(input) = inspect_input(source, field, issues) {
                files.push(input);
            }
        }

        inputs.insert(field.clone(), files);
    }

    inputs
}

fn collect_command_inputs(
    path: &Path,
    wip_modified: SystemTime,
    command: &CommandSpec,
    inputs: &BTreeMap<String, Vec<Input>>,
) -> BTreeMap<PathBuf, SystemTime> {
    let mut command_inputs = BTreeMap::from([(path.to_path_buf(), wip_modified)]);

    for field in command.inputs.iter().map(String::as_str).chain(["rules"]) {
        if field == "logs" {
            continue;
        }

        if let Some(files) = inputs.get(field) {
            for input in files {
                command_inputs.insert(input.path.clone(), input.modified);
            }
        }
    }

    command_inputs
}

fn inspect_wip(path: &Path, config: &Config, verbose: bool) -> Result<BTreeMap<Tag, Vec<String>>> {
    let document = super::load_wip_document(path)?;

    let mut issues = Vec::new();
    let models = collect_models(&document, &mut issues);

    let fields: BTreeSet<String> = config
        .commands
        .iter()
        .flat_map(|command| command.inputs.iter().cloned())
        .chain(["rules".to_owned(), "logs".to_owned()])
        .collect();

    let mut sections = BTreeMap::new();

    for field in fields {
        let values = strings(&document, &field, field == "implementation", &mut issues);
        sections.insert(field, values);
    }

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let inputs = collect_inputs(base, &sections, &mut issues);

    if !issues.is_empty() {
        return Ok(BTreeMap::from([(
            Tag::Repair,
            issues
                .into_iter()
                .map(|issue| format!("    {issue}"))
                .collect(),
        )]));
    }

    let wip_modified = fs::metadata(path)?.modified()?;
    let wip_source = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let wip_is_log = sections["logs"]
        .iter()
        .any(|entry| input_path(base, entry) == wip_source);

    let mut groups = BTreeMap::new();

    for command in &config.commands {
        let mut command_inputs = collect_command_inputs(path, wip_modified, command, &inputs);

        if wip_is_log {
            command_inputs.remove(path);
        }

        inspect_command(
            path,
            command,
            &models,
            &command_inputs,
            verbose,
            &mut groups,
        );
    }

    Ok(groups)
}

fn append_ok_group(
    path: &Path,
    command: &CommandSpec,
    inputs: &BTreeMap<PathBuf, SystemTime>,
    responses: Vec<String>,
    groups: &mut BTreeMap<Tag, Vec<String>>,
) {
    if responses.is_empty() {
        return;
    }

    let lines = groups.entry(Tag::Ok).or_default();

    lines.push(format!("    g {} {}", command.command, display_path(path)));
    lines.extend(responses);
    lines.extend(inputs.keys().map(|input| file_status_line(input, false)));
}

fn inspect_command(
    path: &Path,
    command: &CommandSpec,
    models: &[String],
    inputs: &BTreeMap<PathBuf, SystemTime>,
    verbose: bool,
    groups: &mut BTreeMap<Tag, Vec<String>>,
) {
    let mut pending = Vec::new();
    let mut execution_inputs = BTreeMap::<PathBuf, bool>::new();
    let mut reviews = Vec::new();
    let mut ok = Vec::new();

    for model in models {
        let response = appended_path(path, &format!("{}{model}.md", command.response));

        match inspect_response(&response, inputs) {
            Ok(ResponseState::Stale(response_modified)) => {
                for (input, input_modified) in inputs {
                    let recent = *input_modified > response_modified;

                    if recent || verbose {
                        execution_inputs
                            .entry(input.clone())
                            .and_modify(|current| *current |= recent)
                            .or_insert(recent);
                    }
                }
            }
            Ok(ResponseState::Review) => {
                reviews.push(format!("    open {}", display_path(&response)));
            }
            Ok(ResponseState::Ok) => {
                if verbose {
                    ok.push(file_status_line(&response, false));
                }
            }
            Err(issue) => pending.push(issue),
        }
    }

    if !pending.is_empty() || !execution_inputs.is_empty() {
        if verbose {
            for input in inputs.keys() {
                execution_inputs.entry(input.clone()).or_insert(false);
            }
        }

        let lines = groups.entry(Tag::Exec).or_default();

        lines.push(format!("    g {} {}", command.command, display_path(path)));

        pending.sort();
        pending.dedup();
        lines.extend(pending.into_iter().map(|line| format!("        {line}")));

        for (input, recent) in execution_inputs {
            lines.push(file_status_line(&input, recent));
        }
    }

    if !reviews.is_empty() {
        let lines = groups.entry(Tag::Review).or_default();
        lines.extend(reviews);

        if verbose {
            lines.extend(inputs.keys().map(|input| file_status_line(input, false)));
        }
    }

    append_ok_group(path, command, inputs, ok, groups);
}

fn file_status_line(path: &Path, recent: bool) -> String {
    let label = if recent { "recent" } else { "  ok  " };
    format!("        [{label}] {}", display_path(path))
}
