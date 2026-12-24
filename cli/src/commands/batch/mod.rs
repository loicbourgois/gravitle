use crate::logging::{self, CommandLog};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode, ExitStatus, Stdio},
    thread,
    time::{Duration, SystemTime},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
struct Symbols {
    spinner: Vec<String>,
    repair: String,
    missing_context: String,
    review: String,
    execute: String,
    refresh: String,
    missing_response: String,
    new_input: String,
    input_is_older: String,
    response_ok: String,
    ok: String,
    error: String,
}

static SYMBOLS: std::sync::LazyLock<Symbols> = std::sync::LazyLock::new(|| {
    serde_yaml::from_str(include_str!("config.yml"))
        .expect("embedded batch symbol configuration must be valid")
});

#[derive(Deserialize)]
struct Config {
    batch_max: usize,
    commands: Vec<CommandConfig>,
}

#[derive(Deserialize)]
struct CommandConfig {
    command: String,
    response: String,
    inputs: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Repair,
    Review,
    Execute,
    Ok,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Working,
    Repair,
    MissingContext,
    Review,
    Execute,
    Refresh,
    NewInput,
    InputIsOlder,
    ResponseOk,
    Ok,
    Error,
}

impl Mark {
    fn symbol(self, frame: usize) -> String {
        let symbol: &str = match self {
            Self::Working => &SYMBOLS.spinner[frame % SYMBOLS.spinner.len()],
            Self::Repair => &SYMBOLS.repair,
            Self::MissingContext => &SYMBOLS.missing_context,
            Self::Review => &SYMBOLS.review,
            Self::Execute => &SYMBOLS.execute,
            Self::Refresh => &SYMBOLS.refresh,
            Self::NewInput => &SYMBOLS.new_input,
            Self::InputIsOlder => &SYMBOLS.input_is_older,
            Self::ResponseOk => &SYMBOLS.response_ok,
            Self::Ok => &SYMBOLS.ok,
            Self::Error => &SYMBOLS.error,
        };

        let width = unicode_width::UnicodeWidthStr::width(symbol);

        // iTerm needs extra padding after some emojis.
        let padding = " ".repeat(2usize.saturating_sub(width).max(usize::from(
            self == Self::ResponseOk || self == Self::MissingContext || self == Self::InputIsOlder,
        )));

        format!("{symbol}{padding}")
    }

    fn needs_review(self) -> bool {
        matches!(self, Self::MissingContext | Self::Review | Self::Error)
    }
}

fn response_mark(contents: &str) -> Option<Mark> {
    let status = contents
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())?
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>()
        .to_lowercase();

    match status.as_str() {
        "ok" => Some(Mark::ResponseOk),
        "review" => Some(Mark::Review),
        "missingcontext" => Some(Mark::MissingContext),
        "error" => Some(Mark::Error),
        _ => None,
    }
}

struct Response {
    path: PathBuf,
    before: Option<(SystemTime, u64)>,
    mark: Mark,
    opened: bool,
}

struct Task {
    path: PathBuf,
    command: String,
    kind: Kind,
    repairs: Vec<String>,
    inputs: Vec<(PathBuf, bool)>,
    responses: Vec<Response>,
    mark: Mark,
    error: Option<String>,
}

impl Task {
    fn new(
        path: PathBuf,
        command: String,
        kind: Kind,
        paths: Vec<PathBuf>,
        repairs: Vec<String>,
        inputs: Vec<(PathBuf, bool)>,
    ) -> Self {
        let newest_input = inputs
            .iter()
            .filter_map(|(path, _)| fingerprint(path))
            .map(|(modified, _)| modified)
            .max();

        let responses: Vec<Response> = paths
            .into_iter()
            .map(|path| {
                let current = fingerprint(&path);
                let saved_mark = fs::read_to_string(&path)
                    .ok()
                    .and_then(|contents| response_mark(&contents));

                let stale = newest_input
                    .zip(current)
                    .is_some_and(|(input, (modified, _))| input > modified);

                let response_mark = if current.is_none() {
                    Mark::Execute
                } else if stale {
                    Mark::Refresh
                } else {
                    saved_mark.unwrap_or(Mark::Error)
                };

                Response {
                    path,
                    before: None,
                    mark: response_mark,
                    opened: false,
                }
            })
            .collect();

        let mark = match kind {
            Kind::Repair => Mark::Repair,
            Kind::Execute => Mark::Execute,
            Kind::Ok => Mark::Ok,
            Kind::Review
                if responses
                    .iter()
                    .any(|response| response.mark == Mark::Error) =>
            {
                Mark::Error
            }
            Kind::Review
                if responses
                    .iter()
                    .any(|response| response.mark == Mark::MissingContext) =>
            {
                Mark::MissingContext
            }
            Kind::Review => Mark::Review,
        };

        Self {
            path,
            command,
            kind,
            repairs,
            inputs,
            responses,
            mark,
            error: None,
        }
    }

    fn priority(&self) -> u8 {
        if self.kind == Kind::Repair {
            return if self
                .repairs
                .iter()
                .any(|repair| repair.starts_with("[invalid]"))
            {
                0
            } else {
                1
            };
        }

        if self.kind == Kind::Ok {
            return 8;
        }

        let priority = match self.command.as_str() {
            "flag" => 2,
            "code" => 4,
            "refactor" => 6,
            _ => unreachable!("only supported commands are planned"),
        };

        priority + u8::from(self.kind == Kind::Execute)
    }

    fn fail(&mut self, error: impl Into<String>) {
        self.mark = Mark::Error;
        self.error = Some(error.into());

        for response in &mut self.responses {
            if response.mark == Mark::Working {
                response.mark = Mark::Error;
            }
        }
    }

    fn refresh(&mut self, finished: bool) {
        let generating = !finished && self.kind == Kind::Execute;

        let oldest_response = self
            .responses
            .iter()
            .filter_map(|response| fingerprint(&response.path))
            .map(|(modified, _)| modified)
            .min();

        let mut newest_input: Option<SystemTime> = None;

        for (input, updated) in &mut self.inputs {
            let modified = fingerprint(input).map(|(modified, _)| modified);

            *updated = modified
                .zip(oldest_response)
                .is_some_and(|(input, response)| input > response);

            newest_input = newest_input.max(modified);
        }

        for response in &mut self.responses {
            let current = fingerprint(&response.path);

            response.mark = if generating && (current.is_none() || current == response.before) {
                Mark::Working
            } else {
                match current {
                    None => Mark::Execute,
                    Some((modified, _)) if newest_input.is_some_and(|input| input > modified) => {
                        Mark::Refresh
                    }
                    Some(_) => fs::read_to_string(&response.path)
                        .ok()
                        .and_then(|contents| response_mark(&contents))
                        .unwrap_or(if generating {
                            Mark::Working
                        } else {
                            Mark::Error
                        }),
                }
            };
        }

        if !finished {
            return;
        }

        self.mark = if self
            .responses
            .iter()
            .any(|response| matches!(response.mark, Mark::Execute | Mark::Refresh))
        {
            Mark::Execute
        } else if self
            .responses
            .iter()
            .any(|response| response.mark == Mark::Error)
        {
            Mark::Error
        } else if self
            .responses
            .iter()
            .any(|response| response.mark == Mark::MissingContext)
        {
            Mark::MissingContext
        } else if self
            .responses
            .iter()
            .any(|response| response.mark == Mark::Review)
        {
            Mark::Review
        } else {
            Mark::Ok
        };
    }
}

fn refresh_tasks(tasks: &mut [Task], home: &Path, config: &Config) {
    let now = SystemTime::now();
    let mut plans = BTreeMap::new();

    for task in tasks {
        let planned = plans
            .entry(task.path.clone())
            .or_insert_with(|| plan_wip(home, &task.path, config, now));

        let updated = planned
            .iter()
            .map(|(_, task)| task)
            .find(|updated| updated.command == task.command)
            .or_else(|| {
                planned
                    .iter()
                    .map(|(_, task)| task)
                    .find(|updated| updated.kind == Kind::Repair)
            });

        if task.mark == Mark::Working {
            if let Some(updated) = updated {
                if updated.kind != Kind::Repair {
                    task.inputs = updated.inputs.clone();
                }
            }

            task.refresh(false);
            continue;
        }

        let Some(updated) = updated else {
            let failed = task.error.is_some();
            if task.kind == Kind::Repair {
                task.command.clear();
            }
            task.kind = Kind::Ok;
            task.mark = if failed { Mark::Error } else { Mark::Ok };
            task.repairs.clear();
            task.inputs.clear();
            task.responses.clear();
            continue;
        };

        task.kind = updated.kind;
        task.command = updated.command.clone();

        let failed = task.error.is_some();

        task.mark = if failed { Mark::Error } else { updated.mark };
        task.repairs = updated.repairs.clone();
        task.inputs = updated.inputs.clone();

        let previous = std::mem::take(&mut task.responses);

        task.responses = updated
            .responses
            .iter()
            .map(|response| {
                let previous = previous
                    .iter()
                    .find(|previous| previous.path == response.path);

                let mark = if failed && matches!(response.mark, Mark::Execute | Mark::Refresh) {
                    Mark::Error
                } else {
                    response.mark
                };

                Response {
                    path: response.path.clone(),
                    before: previous.and_then(|response| response.before),
                    mark,
                    opened: previous.is_some_and(|response| response.opened),
                }
            })
            .collect();
    }
}

struct Dashboard {
    interactive: bool,
    lines: usize,
    focus: usize,
}

impl Dashboard {
    fn new(dry_run: bool) -> Self {
        Self {
            interactive: !dry_run && io::stdout().is_terminal(),
            lines: 0,
            focus: 0,
        }
    }

    fn draw(&mut self, body: &str, finished: bool) -> io::Result<()> {
        if !self.interactive && !finished {
            return Ok(());
        }

        let (output, line_count, rewind_limit) = if self.interactive {
            let (columns, height) = terminal_size::terminal_size()
                .map(|(width, height)| (usize::from(width.0), usize::from(height.0)))
                .unwrap_or((80, 24));

            // Reserve a column against automatic wrapping and a row for the cursor.
            let width = columns.saturating_sub(1).max(1);
            let capacity = height.saturating_sub(1).max(1);

            let rows: Vec<String> = body
                .lines()
                .map(|line| {
                    let expanded = line.replace('\t', "    ");
                    let line: String = unicode_segmentation::UnicodeSegmentation::graphemes(
                        expanded.as_str(),
                        true,
                    )
                    .map(|grapheme| {
                        if grapheme.chars().any(char::is_control)
                            || unicode_width::UnicodeWidthStr::width(grapheme) > width
                        {
                            "�"
                        } else {
                            grapheme
                        }
                    })
                    .collect();

                    if unicode_width::UnicodeWidthStr::width(line.as_str()) <= width {
                        return line;
                    }

                    let available = width.saturating_sub(1);
                    let mut prefix_end = 0;
                    let mut prefix_width = 0;

                    for (index, grapheme) in
                        unicode_segmentation::UnicodeSegmentation::grapheme_indices(
                            line.as_str(),
                            true,
                        )
                    {
                        let grapheme_width = unicode_width::UnicodeWidthStr::width(grapheme);

                        if prefix_width + grapheme_width > available / 2 {
                            break;
                        }

                        prefix_end = index + grapheme.len();
                        prefix_width += grapheme_width;
                    }

                    let mut suffix_start = line.len();
                    let mut suffix_width = 0;
                    let suffix_limit = available - prefix_width;

                    for (index, grapheme) in
                        unicode_segmentation::UnicodeSegmentation::grapheme_indices(
                            &line[prefix_end..],
                            true,
                        )
                        .rev()
                    {
                        let grapheme_width = unicode_width::UnicodeWidthStr::width(grapheme);

                        if suffix_width + grapheme_width > suffix_limit {
                            break;
                        }

                        suffix_start = prefix_end + index;
                        suffix_width += grapheme_width;
                    }

                    format!("{}…{}", &line[..prefix_end], &line[suffix_start..])
                })
                .collect();

            let start = self.focus.min(rows.len().saturating_sub(capacity));
            let end = (start + capacity).min(rows.len());

            (rows[start..end].join("\n"), end - start, capacity)
        } else {
            (body.to_owned(), body.lines().count(), usize::MAX)
        };

        let stdout = io::stdout();
        let mut terminal = stdout.lock();

        if self.interactive && self.lines > 0 {
            write!(terminal, "\x1b[{}F\x1b[J", self.lines.min(rewind_limit))?;
        }

        if !output.is_empty() {
            writeln!(terminal, "{output}")?;
        }

        // Keep the cursor on the empty line immediately after the output.
        self.lines = line_count;
        terminal.flush()
    }
}

pub fn run(dry_run: bool, verbose: u8, reverse: bool, all: bool) -> ExitCode {
    let mut log = match logging::open_command_log_file("batch") {
        Ok(log) => log,
        Err(error) => {
            eprintln!("{} [ end ] failure: {error}", Mark::Error.symbol(0));
            return ExitCode::FAILURE;
        }
    };

    let result = execute_batch(&mut log, dry_run, verbose, reverse, all);
    let message = match &result {
        Ok(true) => "[ end ] success".to_owned(),
        Ok(false) => "[ end ] failure".to_owned(),
        Err(error) => format!("[ end ] failure: {error}"),
    };

    let logged = write_log(&mut log, &message);

    if result.is_err() {
        eprintln!("{} {message}", Mark::Error.symbol(0));
    }

    if let Err(error) = &logged {
        eprintln!(
            "{} [ end ] failure: could not write batch log: {error}",
            Mark::Error.symbol(0)
        );
    }

    if matches!(result, Ok(true)) && logged.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn execute_batch(
    log: &mut File,
    dry_run: bool,
    verbose: u8,
    reverse: bool,
    all: bool,
) -> Result<bool> {
    let mut invocation = "g batch".to_owned();

    if dry_run {
        invocation.push_str(" --dry-run");
    }

    if verbose > 0 {
        invocation.push_str(&format!(" -{}", "v".repeat(usize::from(verbose))));
    }

    if reverse {
        invocation.push_str(" -r");
    }

    if all {
        invocation.push_str(" -a");
    }

    write_log(log, &format!("[start] {invocation}"))?;

    let home = PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?);
    let config: Config = serde_yaml::from_str(include_str!("../../config.yml"))?;
    let mut tasks = plan(&home, &config)?;

    // Only -vv includes commands that were already OK when planned.
    if verbose < 2 {
        tasks.retain(|task| task.kind != Kind::Ok);
    }

    if !all {
        tasks.truncate(config.batch_max);
    }

    let limit = tasks
        .iter()
        .take_while(|task| task.kind != Kind::Ok)
        .count();

    // Reverse display only; execute highest-priority actions first.
    let selected: Vec<usize> = if reverse {
        tasks.reverse();
        (tasks.len() - limit..tasks.len()).rev().collect()
    } else {
        (0..limit).collect()
    };

    let mut dashboard = Dashboard::new(dry_run);
    let mut frame = 0;

    if dry_run {
        let output = render(&tasks, &home, frame, verbose, true);

        if !output.is_empty() {
            write_log(log, &output)?;
        }

        dashboard.draw(&output, true)?;
        return Ok(true);
    }

    if let Some(&index) = selected.first() {
        dashboard.focus = render(&tasks[..index], &home, frame, verbose, false)
            .lines()
            .count();
    }

    let initial = render(&tasks, &home, frame, verbose, false);

    if !initial.is_empty() {
        write_log(log, &initial)?;
    }

    dashboard.draw(&initial, false)?;

    for (position, &index) in selected.iter().enumerate() {
        refresh_tasks(&mut tasks, &home, &config);

        dashboard.focus = render(&tasks[..index], &home, frame, verbose, false)
            .lines()
            .count();

        if let Err(error) = perform(
            index,
            &mut tasks,
            &home,
            &config,
            &mut dashboard,
            &mut frame,
            verbose,
        ) {
            tasks[index].fail(error.to_string());
        }

        refresh_tasks(&mut tasks, &home, &config);

        let output = render(
            std::slice::from_ref(&tasks[index]),
            &home,
            frame,
            verbose,
            false,
        );

        if !output.is_empty() {
            write_log(log, &output)?;
        }

        if position + 1 < selected.len() {
            dashboard.draw(&render(&tasks, &home, frame, verbose, false), false)?;
        }
    }

    refresh_tasks(&mut tasks, &home, &config);

    let output = render(&tasks, &home, frame, verbose, false);

    if !output.is_empty() {
        write_log(log, &output)?;
    }

    dashboard.draw(&output, true)?;

    Ok(selected
        .iter()
        .all(|&index| tasks[index].mark != Mark::Error))
}

fn plan(home: &Path, config: &Config) -> Result<Vec<Task>> {
    let mut paths = Vec::new();
    collect_wip_files(
        &home.join("github.com/loicbourgois/gravitle/wip"),
        &mut paths,
    )?;

    let now = SystemTime::now();
    let mut planned = Vec::new();

    for path in paths {
        planned.extend(plan_wip(home, &path, config, now));
    }

    planned.sort_by(|(left_age, left), (right_age, right)| {
        left.priority()
            .cmp(&right.priority())
            .then_with(|| left_age.cmp(right_age))
            .then_with(|| left.path.cmp(&right.path))
    });

    Ok(planned.into_iter().map(|(_, task)| task).collect())
}

fn plan_wip(home: &Path, path: &Path, config: &Config, now: SystemTime) -> Vec<(i128, Task)> {
    let mut all_inputs = BTreeMap::new();

    if let Some((modified, _)) = fingerprint(path) {
        all_inputs.insert(path.to_path_buf(), modified);
    }

    let repair_task = |repairs: Vec<String>| {
        Task::new(
            path.to_path_buf(),
            String::new(),
            Kind::Repair,
            Vec::new(),
            repairs,
            Vec::new(),
        )
    };

    let loaded = (|| -> Result<serde_json::Value> {
        let document: serde_json::Value = serde_yaml::from_str(&fs::read_to_string(path)?)?;

        if !document.is_object() {
            return Err("WIP YAML must be a mapping".into());
        }

        Ok(document)
    })();

    let document = match loaded {
        Ok(document) => document,
        Err(error) => {
            return vec![(
                average_input_age(&all_inputs, now),
                repair_task(vec![format!("[invalid] {error}")]),
            )];
        }
    };

    let mut repairs = Vec::new();
    let enabled = enabled_commands(&document, config, &mut repairs);

    let models = if enabled.is_empty() {
        Vec::new()
    } else {
        match strings(&document, "models", true) {
            Ok(models) if !models.is_empty() => models,
            Ok(_) => {
                repairs.push("[invalid] models must contain at least one model".to_owned());
                Vec::new()
            }
            Err(error) => {
                repairs.push(format!("[invalid] {error}"));
                Vec::new()
            }
        }
    };

    let configuration_valid = repairs.is_empty();
    let mut command_tasks = Vec::new();

    for definition in enabled {
        let mut command_repairs = Vec::new();
        let inputs =
            collect_command_inputs(path, &document, definition, home, &mut command_repairs);

        all_inputs.extend(
            inputs
                .iter()
                .map(|(path, modified)| (path.clone(), *modified)),
        );

        let task = plan_command(path, definition, &models, &inputs, &mut command_repairs);

        if configuration_valid && command_repairs.is_empty() {
            command_tasks.push((average_input_age(&inputs, now), task));
        }

        repairs.extend(command_repairs);
    }

    if !repairs.is_empty() {
        repairs.sort();
        repairs.dedup();

        command_tasks.push((average_input_age(&all_inputs, now), repair_task(repairs)));
    }

    command_tasks
}

fn enabled_commands<'config>(
    document: &serde_json::Value,
    config: &'config Config,
    repairs: &mut Vec<String>,
) -> Vec<&'config CommandConfig> {
    let ignored = match document.get("ignore") {
        None => None,
        Some(value) => match value.as_object() {
            Some(ignored) => Some(ignored),
            None => {
                repairs.push("[invalid] ignore must be a mapping".to_owned());
                None
            }
        },
    };

    let mut enabled = Vec::new();

    for definition in &config.commands {
        if !matches!(definition.command.as_str(), "flag" | "code" | "refactor") {
            continue;
        }

        match ignored.and_then(|ignored| ignored.get(&definition.command)) {
            None | Some(serde_json::Value::Bool(false)) => {
                enabled.push(definition);
            }
            Some(serde_json::Value::Bool(true)) => {}
            Some(_) => repairs.push(format!(
                "[invalid] ignore.{} must be a boolean",
                definition.command
            )),
        }
    }

    enabled
}

fn collect_command_inputs(
    path: &Path,
    document: &serde_json::Value,
    definition: &CommandConfig,
    home: &Path,
    repairs: &mut Vec<String>,
) -> BTreeMap<PathBuf, SystemTime> {
    let mut inputs = BTreeMap::new();

    if let Some((modified, _)) = fingerprint(path) {
        inputs.insert(path.to_path_buf(), modified);
    }

    let base = path.parent().unwrap_or_else(|| Path::new("."));

    for field in &definition.inputs {
        let required = matches!(
            (definition.command.as_str(), field.as_str()),
            ("flag", "specifications") | ("code" | "refactor", "implementation")
        );

        let entries = match strings(document, field, required) {
            Ok(entries) => entries,
            Err(error) => {
                repairs.push(format!("[invalid] {}: {error}", definition.command));
                continue;
            }
        };

        if required && entries.is_empty() {
            repairs.push(format!(
                "[invalid] {}: .{field} must list at least one file",
                definition.command
            ));
        }

        for entry in entries {
            if field == "rules" && !entry.starts_with("file://") {
                continue;
            }

            let input = base.join(entry.strip_prefix("file://").unwrap_or(&entry));

            match fingerprint(&input) {
                Some((modified, _)) => {
                    if field != "logs" {
                        inputs.insert(input, modified);
                    }
                }
                None => repairs.push(format!(
                    "[missing] {}: {field} input {}",
                    definition.command,
                    logging::normalize_paths(&input.display().to_string(), home)
                )),
            }
        }
    }

    // Exclude log aliases without removing the WIP file itself.
    let log_paths: std::collections::BTreeSet<PathBuf> = document
        .get("logs")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(|entry| base.join(entry.strip_prefix("file://").unwrap_or(entry)))
        .map(|input| fs::canonicalize(&input).unwrap_or(input))
        .collect();

    inputs.retain(|input, _| {
        if input.as_path() == path {
            return true;
        }

        let identity = fs::canonicalize(input).unwrap_or_else(|_| input.clone());

        !log_paths.contains(&identity)
    });

    inputs
}

fn plan_command(
    path: &Path,
    definition: &CommandConfig,
    models: &[String],
    inputs: &BTreeMap<PathBuf, SystemTime>,
    repairs: &mut Vec<String>,
) -> Task {
    let mut names = std::collections::BTreeSet::new();
    let mut responses = Vec::new();

    for model in models {
        let short = match model_short_name(model, &definition.command) {
            Ok(short) => short,
            Err(error) => {
                repairs.push(format!("[invalid] {error}"));
                continue;
            }
        };

        if !names.insert(short.clone()) {
            repairs.push(format!(
                "[invalid] {}: models have colliding response filenames: {short}",
                definition.command
            ));
            continue;
        }

        let mut response = path.as_os_str().to_os_string();
        response.push(format!("{}{short}.md", definition.response));
        responses.push(PathBuf::from(response));
    }

    let oldest_response = responses
        .iter()
        .filter_map(|response| fingerprint(response))
        .map(|(modified, _)| modified)
        .min();

    let input_rows = inputs
        .iter()
        .map(|(path, modified)| {
            (
                path.clone(),
                oldest_response.is_some_and(|response| *modified > response),
            )
        })
        .collect();

    let mut task = Task::new(
        path.to_path_buf(),
        definition.command.clone(),
        Kind::Review,
        responses,
        Vec::new(),
        input_rows,
    );

    if task
        .responses
        .iter()
        .any(|response| matches!(response.mark, Mark::Execute | Mark::Refresh))
    {
        task.kind = Kind::Execute;
        task.mark = Mark::Execute;
    } else if task
        .responses
        .iter()
        .all(|response| response.mark == Mark::ResponseOk)
    {
        task.kind = Kind::Ok;
        task.mark = Mark::Ok;
    }

    task
}

fn average_input_age(inputs: &BTreeMap<PathBuf, SystemTime>, now: SystemTime) -> i128 {
    if inputs.is_empty() {
        return i128::MAX;
    }

    let total: i128 = inputs
        .values()
        .map(|modified| match now.duration_since(*modified) {
            Ok(age) => age.as_nanos() as i128,
            Err(error) => -(error.duration().as_nanos() as i128),
        })
        .sum();

    total / inputs.len() as i128
}

fn perform(
    index: usize,
    tasks: &mut [Task],
    home: &Path,
    config: &Config,
    dashboard: &mut Dashboard,
    frame: &mut usize,
    verbose: u8,
) -> io::Result<()> {
    let task = &mut tasks[index];

    if task.mark == Mark::Ok {
        return Ok(());
    }

    let idle_mark = task.mark;
    let executing = task.kind != Kind::Repair && matches!(task.mark, Mark::Execute | Mark::Refresh);

    let opened_paths: Vec<PathBuf> = if !executing && task.kind != Kind::Repair {
        task.responses
            .iter()
            .filter(|response| response.mark.needs_review())
            .map(|response| response.path.clone())
            .collect()
    } else {
        Vec::new()
    };

    let mut command = if executing {
        task.kind = Kind::Execute;

        for response in &mut task.responses {
            response.before = fingerprint(&response.path);
            response.mark = Mark::Working;
        }

        let mut command = Command::new(env::current_exe()?);
        command.arg(&task.command).arg(&task.path);
        command
    } else {
        let mut command = Command::new("open");

        if task.kind == Kind::Repair {
            command.arg(&task.path);
        } else {
            task.kind = Kind::Review;
            command.args(&opened_paths);
        }

        command
    };

    task.mark = Mark::Working;

    // Child commands retain their own timestamped command logs.
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;

    let result = (|| -> io::Result<ExitStatus> {
        loop {
            refresh_tasks(tasks, home, config);

            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }

            dashboard.draw(&render(tasks, home, *frame, verbose, false), false)?;
            *frame = (*frame + 1) % SYMBOLS.spinner.len();
            thread::sleep(Duration::from_millis(100));
        }
    })();

    let status = match result {
        Ok(status) => status,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };

    if executing {
        tasks[index].refresh(true);
    } else {
        tasks[index].mark = idle_mark;
    }

    if !status.success() {
        tasks[index].fail(format!("Command exited with {status}"));
    } else if !executing {
        for response in &mut tasks[index].responses {
            if opened_paths.contains(&response.path) {
                response.opened = true;
            }
        }
    }

    Ok(())
}

fn fingerprint(path: &Path) -> Option<(SystemTime, u64)> {
    let metadata = fs::metadata(path).ok()?;

    if !metadata.is_file() {
        return None;
    }

    Some((metadata.modified().ok()?, metadata.len()))
}

fn render(tasks: &[Task], home: &Path, frame: usize, verbose: u8, dry_run: bool) -> String {
    let mut lines = Vec::new();
    let display = |path: &Path| logging::normalize_paths(&path.display().to_string(), home);
    let symbol = |mark: Mark| {
        if !dry_run && matches!(mark, Mark::Execute | Mark::Refresh) {
            Mark::Working.symbol(frame)
        } else {
            mark.symbol(frame)
        }
    };

    for task in tasks {
        if dry_run && task.mark == Mark::Ok && verbose < 2 {
            continue;
        }

        let mut details = Vec::new();

        for repair in &task.repairs {
            details.push(format!("    {} {repair}", symbol(Mark::Error)));
        }

        for (input, updated) in &task.inputs {
            if verbose >= 1 && (*updated || verbose >= 2) {
                let input_mark = if *updated {
                    Mark::NewInput
                } else {
                    Mark::InputIsOlder
                };

                details.push(format!("    {} {}", symbol(input_mark), display(input),));
            }
        }

        for response in &task.responses {
            let response_symbol = if response.mark == Mark::Execute {
                SYMBOLS.missing_response.clone()
            } else {
                symbol(response.mark)
            };

            if task.kind == Kind::Review && !response.opened && response.mark.needs_review() {
                details.push(format!(
                    "    {response_symbol} open {}",
                    display(&response.path),
                ));
            } else {
                details.push(format!("    {response_symbol} {}", display(&response.path),));
            }
        }

        if let Some(error) = &task.error {
            details.push(format!("    {} {error}", symbol(Mark::Error)));
        }

        let action = if task.kind == Kind::Repair || task.command.is_empty() {
            format!("open {}", display(&task.path))
        } else {
            format!("g {} {}", task.command, display(&task.path))
        };

        lines.push(format!("{} {action}", symbol(task.mark)));
        lines.extend(details);
    }

    lines.join("\n")
}

fn write_log(file: &mut File, message: &str) -> io::Result<()> {
    let message = env::var_os("HOME")
        .map(|home| logging::normalize_paths(message, Path::new(&home)))
        .unwrap_or_else(|| message.to_owned());

    writeln!(file, "{}", CommandLog::timestamped_message(&message))?;
    file.flush()?;
    logging::record(&message);
    Ok(())
}

fn collect_wip_files(directory: &Path, paths: &mut Vec<PathBuf>) -> io::Result<()> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };

    for entry in entries {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let path = entry.path();

        if file_type.is_dir() {
            collect_wip_files(&path, paths)?;
        } else if file_type.is_file()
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

fn strings(document: &serde_json::Value, field: &str, required: bool) -> Result<Vec<String>> {
    let Some(value) = document.get(field) else {
        return if required {
            Err(format!("Missing YAML field: {field}").into())
        } else {
            Ok(Vec::new())
        };
    };

    let entries = value
        .as_array()
        .ok_or_else(|| format!("{field} must be a list"))?;

    entries
        .iter()
        .map(|entry| {
            entry
                .as_str()
                .filter(|entry| !entry.trim().is_empty())
                .map(str::to_owned)
                .ok_or_else(|| format!("{field} entries must be nonempty strings").into())
        })
        .collect()
}

fn model_short_name(route: &str, command: &str) -> Result<String> {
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
        ["openrouter", _, _, model, _] => Ok((*model).to_owned()),
        ["openai", model, _] if command != "flag" => Ok((*model).to_owned()),
        _ => Err(format!("Unsupported {command} model route: {route}").into()),
    }
}
