mod response;
mod task;

use response::Response;
use task::Task;

use super::strings;
use crate::logging::{self, CommandLog};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    thread,
    time::{Duration, SystemTime},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

struct RunningAction {
    index: usize,
    child: Child,
    executing: bool,
    idle_mark: Mark,
    opened_paths: Vec<PathBuf>,
}

impl RunningAction {
    fn poll(&mut self, task: &mut Task) -> io::Result<bool> {
        let Some(status) = self.child.try_wait()? else {
            return Ok(false);
        };

        if self.executing {
            task.refresh(true);
        } else {
            task.mark = self.idle_mark;
        }

        if !status.success() {
            task.fail(format!("Command exited with {status}"));
        } else if !self.executing {
            for response in &mut task.responses {
                if self.opened_paths.contains(&response.path) {
                    response.opened = true;
                }
            }
        }

        Ok(true)
    }
}

impl Drop for RunningAction {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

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

#[derive(Deserialize)]
struct Config {
    batch_max: usize,
    commands: Vec<CommandConfig>,
    #[serde(flatten)]
    symbols: Symbols,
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
    fn symbol(self, frame: usize, symbols: &Symbols) -> String {
        let symbol: &str = match self {
            Self::Working => &symbols.spinner[frame % symbols.spinner.len()],
            Self::Repair => &symbols.repair,
            Self::MissingContext => &symbols.missing_context,
            Self::Review => &symbols.review,
            Self::Execute => &symbols.execute,
            Self::Refresh => &symbols.refresh,
            Self::NewInput => &symbols.new_input,
            Self::InputIsOlder => &symbols.input_is_older,
            Self::ResponseOk => &symbols.response_ok,
            Self::Ok => &symbols.ok,
            Self::Error => &symbols.error,
        };

        // iTerm needs extra padding after some emojis.
        let minimum_padding = usize::from(matches!(
            self,
            Self::ResponseOk | Self::MissingContext | Self::InputIsOlder
        ));
        let padding = " ".repeat(2usize.saturating_sub(symbol.width()).max(minimum_padding));

        format!("{symbol}{padding}")
    }

    fn needs_review(self) -> bool {
        matches!(self, Self::MissingContext | Self::Review | Self::Error)
    }
}

fn response_mark(contents: &str) -> Option<Mark> {
    let contents = logging::unwrap_response_fences(contents);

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

fn responses_mark(responses: &[Response]) -> Mark {
    if responses
        .iter()
        .any(|response| matches!(response.mark, Mark::Execute | Mark::Refresh))
    {
        return Mark::Execute;
    }

    for mark in [
        Mark::Error,
        Mark::MissingContext,
        Mark::Review,
        Mark::Working,
    ] {
        if responses.iter().any(|response| response.mark == mark) {
            return mark;
        }
    }

    if !responses.is_empty()
        && responses
            .iter()
            .all(|response| response.mark == Mark::ResponseOk)
    {
        Mark::Ok
    } else {
        Mark::Error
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
            .find(|(_, updated)| updated.command == task.command)
            .or_else(|| {
                planned
                    .iter()
                    .find(|(_, updated)| updated.kind == Kind::Repair)
            })
            .map(|(_, updated)| updated);

        task.update_from_plan(updated);
    }
}

struct Dashboard {
    interactive: bool,
    lines: usize,
}

fn fit_dashboard_line(line: &str, width: usize) -> String {
    let expanded = line.replace('\t', "    ");
    let line: String = expanded
        .as_str()
        .graphemes(true)
        .filter(|grapheme| !grapheme.chars().any(char::is_control) && grapheme.width() <= width)
        .collect();

    if line.as_str().width() <= width {
        return line;
    }

    let available = width.saturating_sub(1);
    let mut prefix_end = 0;
    let mut prefix_width = 0;

    for (index, grapheme) in line.as_str().grapheme_indices(true) {
        let grapheme_width = grapheme.width();

        if prefix_width + grapheme_width > available / 2 {
            break;
        }

        prefix_end = index + grapheme.len();
        prefix_width += grapheme_width;
    }

    let mut suffix_start = line.len();
    let mut suffix_width = 0;
    let suffix_limit = available - prefix_width;

    for (index, grapheme) in line[prefix_end..].grapheme_indices(true).rev() {
        let grapheme_width = grapheme.width();

        if suffix_width + grapheme_width > suffix_limit {
            break;
        }

        suffix_start = prefix_end + index;
        suffix_width += grapheme_width;
    }

    format!("{}…{}", &line[..prefix_end], &line[suffix_start..])
}

impl Dashboard {
    fn new(dry_run: bool) -> Self {
        Self {
            interactive: !dry_run && io::stdout().is_terminal(),
            lines: 0,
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
                .map(|line| fit_dashboard_line(line, width))
                .collect();

            let visible_rows = &rows[..rows.len().min(capacity)];

            (visible_rows.join("\n"), visible_rows.len(), capacity)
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
    let report_error = |message: &str| {
        let message = logging::normalize_message_paths(message);
        eprintln!("❌ {message}");
    };

    let mut log = match logging::open_command_log_file("batch") {
        Ok(log) => log,
        Err(error) => {
            report_error(&format!("[ end ] failure: {error}"));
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
        report_error(&message);
    }

    if let Err(error) = &logged {
        report_error(&format!(
            "[ end ] failure: could not write batch log: {error}"
        ));
    }

    if matches!(result, Ok(true)) && logged.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

pub(crate) fn format_invocation(dry_run: bool, verbose: u8, reverse: bool, all: bool) -> String {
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

    invocation
}

fn execute_batch(
    log: &mut File,
    dry_run: bool,
    verbose: u8,
    reverse: bool,
    all: bool,
) -> Result<bool> {
    let invocation = format_invocation(dry_run, verbose, reverse, all);
    write_log(log, &format!("[start] {invocation}"))?;

    let home = PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?);
    let config_path = home.join("github.com/loicbourgois/gravitle/cli/src/config.yml");
    let config: Config = serde_yaml::from_str(&fs::read_to_string(config_path)?)?;
    let mut tasks = plan(&home, &config)?;

    // Live renders retain completed actions within the batch_max view.
    if dry_run && verbose < 2 {
        tasks.retain(|task| task.kind != Kind::Ok);
    }

    if !all {
        tasks.truncate(config.batch_max);
    }

    let limit = tasks
        .iter()
        .take_while(|task| task.kind != Kind::Ok)
        .count();

    // Reverse display only; launch highest-priority actions first.
    let selected: Vec<usize> = if reverse {
        tasks.reverse();
        (tasks.len() - limit..tasks.len()).rev().collect()
    } else {
        (0..limit).collect()
    };

    if dry_run {
        let output = render(&tasks, &home, 0, verbose, true, &config.symbols);

        if !output.is_empty() {
            write_log(log, &output)?;
        }

        Dashboard::new(true).draw(&output, true)?;
        return Ok(true);
    }

    execute_actions(log, &mut tasks, &selected, &home, &config, verbose)
}

fn execute_actions(
    log: &mut File,
    tasks: &mut [Task],
    selected: &[usize],
    home: &Path,
    config: &Config,
    verbose: u8,
) -> Result<bool> {
    let mut dashboard = Dashboard::new(false);
    let mut frame = 0;
    let initial = render(tasks, home, frame, verbose, false, &config.symbols);

    if !initial.is_empty() {
        write_log(log, &initial)?;
    }

    dashboard.draw(&initial, false)?;

    let mut running = Vec::with_capacity(selected.len());

    // Start every selected action before waiting for any of them.
    for &index in selected {
        match perform(index, &mut tasks[index]) {
            Ok(Some(action)) => running.push(action),
            Ok(None) => {}
            Err(error) => tasks[index].fail(error.to_string()),
        }
    }

    loop {
        let mut completed = Vec::new();
        let mut position = 0;

        while position < running.len() {
            let index = running[position].index;

            match running[position].poll(&mut tasks[index]) {
                Ok(false) => position += 1,
                result => {
                    if let Err(error) = result {
                        tasks[index].fail(error.to_string());
                    }

                    running.swap_remove(position);
                    completed.push(index);
                }
            }
        }

        // Re-evaluate the entire view, including completed actions.
        refresh_tasks(tasks, home, config);

        for index in completed {
            let output = render(
                std::slice::from_ref(&tasks[index]),
                home,
                frame,
                verbose,
                false,
                &config.symbols,
            );

            if !output.is_empty() {
                write_log(log, &output)?;
            }
        }

        let finished = running.is_empty();
        let output = render(tasks, home, frame, verbose, false, &config.symbols);

        if finished && !output.is_empty() {
            write_log(log, &output)?;
        }

        dashboard.draw(&output, finished)?;

        if finished {
            break;
        }

        frame = (frame + 1) % config.symbols.spinner.len();
        thread::sleep(Duration::from_millis(100));
    }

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

    let document = match super::load_wip_document(path) {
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
        Some(serde_json::Value::Object(ignored)) => Some(ignored),
        Some(_) => {
            repairs.push("[invalid] ignore must be a mapping".to_owned());
            None
        }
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

        responses.push(super::appended_path(
            path,
            &format!("{}{short}.md", definition.response),
        ));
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

    if task.mark == Mark::Execute {
        task.kind = Kind::Execute;
    } else if task.mark == Mark::Ok {
        task.kind = Kind::Ok;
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

fn perform(index: usize, task: &mut Task) -> io::Result<Option<RunningAction>> {
    if task.mark == Mark::Ok {
        return Ok(None);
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
            response.before = fingerprint(&response.path).map(|(modified, _)| modified);
            response.mark = Mark::Working;
        }

        let mut command = Command::new(env::current_exe()?);
        command
            .env(logging::OUTPUT_DELEGATED_ENV, "1")
            .arg(&task.command)
            .arg(&task.path);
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

    // Child commands retain their own timestamped command logs.
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;

    task.mark = Mark::Working;

    Ok(Some(RunningAction {
        index,
        child,
        executing,
        idle_mark,
        opened_paths,
    }))
}

fn fingerprint(path: &Path) -> Option<(SystemTime, u64)> {
    let metadata = fs::metadata(path).ok()?;

    if !metadata.is_file() {
        return None;
    }

    Some((metadata.modified().ok()?, metadata.len()))
}

fn render(
    tasks: &[Task],
    home: &Path,
    frame: usize,
    verbose: u8,
    dry_run: bool,
    symbols: &Symbols,
) -> String {
    let mut lines = Vec::new();
    let display = |path: &Path| logging::normalize_paths(&path.display().to_string(), home);

    for task in tasks {
        if dry_run && task.mark == Mark::Ok && verbose < 2 {
            continue;
        }

        let executing = task.kind == Kind::Execute && task.mark == Mark::Working;
        let symbol = |mark: Mark| {
            if dry_run && mark == Mark::Working {
                Mark::Execute.symbol(frame, symbols)
            } else if !dry_run && matches!(mark, Mark::Execute | Mark::Refresh) {
                if executing {
                    Mark::Working.symbol(frame, symbols)
                } else if mark == Mark::Execute {
                    symbols.missing_response.clone()
                } else {
                    Mark::NewInput.symbol(frame, symbols)
                }
            } else {
                mark.symbol(frame, symbols)
            }
        };

        let action = if task.kind == Kind::Repair || task.command.is_empty() {
            format!("open {}", display(&task.path))
        } else {
            format!("g {} {}", task.command, display(&task.path))
        };

        let task_mark = if !dry_run
            && task.mark == Mark::Execute
            && !task
                .responses
                .iter()
                .any(|response| response.mark == Mark::Execute)
        {
            Mark::Refresh
        } else {
            task.mark
        };

        lines.push(format!("{} {action}", symbol(task_mark)));

        for repair in &task.repairs {
            lines.push(format!("    {} {repair}", symbol(Mark::Error)));
        }

        for (input, updated) in &task.inputs {
            if verbose >= 1 && (*updated || verbose >= 2) {
                let input_mark = if *updated {
                    Mark::NewInput
                } else {
                    Mark::InputIsOlder
                };

                lines.push(format!("    {} {}", symbol(input_mark), display(input)));
            }
        }

        for response in &task.responses {
            let response_symbol = if dry_run && response.mark == Mark::Execute {
                symbols.missing_response.clone()
            } else {
                symbol(response.mark)
            };

            let open_prefix =
                if task.kind == Kind::Review && !response.opened && response.mark.needs_review() {
                    "open "
                } else {
                    ""
                };

            lines.push(format!(
                "    {response_symbol} {open_prefix}{}",
                display(&response.path)
            ));
        }

        if let Some(error) = &task.error {
            lines.push(format!("    {} {error}", symbol(Mark::Error)));
        }
    }

    lines.join("\n")
}

fn write_log(file: &mut File, message: &str) -> io::Result<()> {
    let message = logging::normalize_message_paths(message);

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
