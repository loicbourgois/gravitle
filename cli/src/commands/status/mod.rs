use crate::logging::{CommandLog, display_path};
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

enum ResponseStatus {
    MissingContext,
    Review,
    Ok,
    Error,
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
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let root = PathBuf::from(home).join("github.com/loicbourgois/gravitle/wip");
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

    if values
        .iter()
        .any(|value| value.as_str().is_none_or(|value| value.trim().is_empty()))
    {
        issues.push(format!(
            "[invalid] `.{field}` entries must be nonempty strings"
        ));
    }

    values
        .iter()
        .filter_map(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
        .collect()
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

fn appended_path(path: &Path, suffix: &str) -> PathBuf {
    let mut output = path.as_os_str().to_owned();
    output.push(suffix);
    PathBuf::from(output)
}

fn collect_models(document: &Value, issues: &mut Vec<String>) -> Vec<String> {
    let routes = strings(document, "models", true, issues);
    let mut models = Vec::new();
    let mut output_names = BTreeSet::new();

    for route in routes {
        match model_short_name(&route) {
            Some(short) if output_names.insert(short.to_owned()) => {
                models.push(short.to_owned());
            }
            Some(short) => issues.push(format!(
                "[invalid] `.models` has colliding response filenames: {short}"
            )),
            None => issues.push(format!(
                "[invalid] `.models` contains an unsupported route: {route}"
            )),
        }
    }

    models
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

            match fs::metadata(&source) {
                Ok(metadata) if metadata.is_file() => match metadata.modified() {
                    Ok(modified) => files.push(Input {
                        path: source,
                        modified,
                    }),
                    Err(error) => issues.push(format!(
                        "[invalid] `.{field}` cannot inspect {}: {error}",
                        display_path(&source)
                    )),
                },
                Ok(_) => issues.push(format!(
                    "[invalid] `.{field}` must reference files: {}",
                    display_path(&source)
                )),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    issues.push(format!("[missing] {}", display_path(&source)));
                }
                Err(error) => issues.push(format!(
                    "[invalid] `.{field}` cannot inspect {}: {error}",
                    display_path(&source)
                )),
            }
        }

        inputs.insert(field.clone(), files);
    }

    inputs
}

fn inspect_wip(path: &Path, config: &Config, verbose: bool) -> Result<BTreeMap<Tag, Vec<String>>> {
    let document: Value = serde_yaml::from_str(&fs::read_to_string(path)?)?;

    if !document.is_object() {
        return Err("WIP YAML must be a mapping".into());
    }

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
    let mut groups = BTreeMap::new();

    for command in &config.commands {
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
    lines.extend(
        inputs
            .keys()
            .map(|input| format!("        [  ok  ] {}", display_path(input))),
    );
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

        let modified = fs::metadata(&response).and_then(|metadata| {
            if metadata.is_file() {
                metadata.modified()
            } else {
                Err(io::Error::other("response is not a file"))
            }
        });

        let modified = match modified {
            Ok(modified) => modified,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                pending.push(format!("[missing] {}", display_path(&response)));
                continue;
            }
            Err(error) => {
                pending.push(format!(
                    "cannot inspect response {}: {error}",
                    display_path(&response)
                ));
                continue;
            }
        };

        if inputs
            .values()
            .any(|input_modified| *input_modified > modified)
        {
            for (input, input_modified) in inputs {
                let recent = *input_modified > modified;

                if recent || verbose {
                    execution_inputs
                        .entry(input.clone())
                        .and_modify(|current| *current |= recent)
                        .or_insert(recent);
                }
            }
            continue;
        }

        match fs::read_to_string(&response) {
            Ok(contents) => match ResponseStatus::parse(&contents) {
                ResponseStatus::Review | ResponseStatus::MissingContext => {
                    reviews.push(format!("    open {}", display_path(&response)));
                }
                ResponseStatus::Ok => {
                    if verbose {
                        ok.push(format!("        [  ok  ] {}", display_path(&response)));
                    }
                }
                ResponseStatus::Error => {
                    pending.push(format!(
                        "invalid response status: {}",
                        display_path(&response)
                    ));
                }
            },
            Err(error) => pending.push(format!(
                "cannot read response {}: {error}",
                display_path(&response)
            )),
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
            let label = if recent { "recent" } else { "  ok  " };
            lines.push(format!("        [{label}] {}", display_path(&input)));
        }
    }

    if !reviews.is_empty() {
        let lines = groups.entry(Tag::Review).or_default();
        lines.extend(reviews);

        if verbose {
            lines.extend(
                inputs
                    .keys()
                    .map(|input| format!("        [  ok  ] {}", display_path(input))),
            );
        }
    }

    append_ok_group(path, command, inputs, ok, groups);
}
