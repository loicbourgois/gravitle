#[cfg(test)]
#[path = "logging_test.rs"]
mod tests;

use std::io::Read;
use std::{
    collections::VecDeque,
    env,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, Seek, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

use chrono::Utc;
use fs2::FileExt;

const LOG_LIMIT: usize = 100;

pub const OUTPUT_DELEGATED_ENV: &str = "GRAVITLE_CLI_OUTPUT_DELEGATED";

pub struct CommandLog {
    file: File,
    home: PathBuf,
}

pub fn open_command_log_file(command: &str) -> Result<File, Box<dyn std::error::Error>> {
    Ok(CommandLog::open(command)?.file)
}

pub fn write_command_log_message(file: &mut File, message: &str) -> io::Result<()> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let normalize = |text: &str| match home.as_deref() {
        Some(home) => normalize_paths(text, home),
        None => text.to_owned(),
    };
    let message = normalize(message);

    let delegated = env::var_os(OUTPUT_DELEGATED_ENV).as_deref() == Some(std::ffi::OsStr::new("1"));

    if !delegated {
        record(&message);
    }

    let timestamped = CommandLog::timestamped_message(&message);

    FileExt::lock_exclusive(file)?;

    let result = (|| -> io::Result<()> {
        file.rewind()?;

        let mut existing = String::new();
        file.read_to_string(&mut existing)?;

        let mut lines: VecDeque<String> = existing.lines().map(normalize).collect();
        lines.extend(timestamped.lines().map(str::to_owned));

        file.rewind()?;
        file.set_len(0)?;

        for line in lines {
            writeln!(file, "{line}")?;
        }

        file.flush()
    })();

    let unlock_result = FileExt::unlock(file);
    result?;
    unlock_result?;

    if delegated {
        return forward_delegated_output(
            io::Cursor::new(format!("{message}\n")),
            &mut io::stdout(),
        );
    }

    let stdout = io::stdout();
    let mut terminal = stdout.lock();
    writeln!(terminal, "{timestamped}")?;
    terminal.flush()
}

fn acquire_log_lock(path: &Path) -> io::Result<File> {
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    lock.lock_exclusive()?;
    Ok(lock)
}

pub(crate) fn reset_command_logs(names: &[&str]) -> io::Result<()> {
    if env::var_os(OUTPUT_DELEGATED_ENV).as_deref() == Some(std::ffi::OsStr::new("1")) {
        return Ok(());
    }

    let home = env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is not set"))?;
    let directory = PathBuf::from(home).join("github.com/loicbourgois/gravitle/cli/logs");

    fs::create_dir_all(&directory)?;

    for name in names {
        let path = directory.join(name);
        let _lock = acquire_log_lock(&path.with_extension("lock"))?;

        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)?;
    }

    Ok(())
}

impl CommandLog {
    pub fn open(command: &str) -> io::Result<Self> {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("HOME is not set"))?;
        let directory = home.join("github.com/loicbourgois/gravitle/logs/commands");

        fs::create_dir_all(&directory)?;

        let file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(directory.join(format!("{command}.log")))?;

        Ok(Self { file, home })
    }

    pub fn message(&mut self, message: &str) -> io::Result<()> {
        write_command_log_message(&mut self.file, &normalize_paths(message, &self.home))
    }


    pub fn timestamped_message(message: &str) -> String {
        let message = match env::var_os("HOME") {
            Some(home) => normalize_paths(message, Path::new(&home)),
            None => message.to_owned(),
        };
        let timestamp = Utc::now().format("[%Y-%m-%d %H:%M:%S]").to_string();

        message
            .split('\n')
            .map(|line| format!("{timestamp} {line}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub(crate) fn record(message: &str) {
    let Some(home) = env::var_os("HOME") else {
        return;
    };
    let home = Path::new(&home);
    let directory = home.join("github.com/loicbourgois/gravitle/cli/logs");

    // Logging is best-effort and must not change command behavior.
    let _ = write_record(&directory, home, message);
}

fn forward_delegated_output(reader: impl BufRead, terminal: &mut impl Write) -> io::Result<()> {
    drain_command_output(reader, |chunk| {
        let _guard = COMMAND_OUTPUT_LOCK
            .lock()
            .map_err(|_| io::Error::other("command output lock poisoned"))?;

        terminal.write_all(chunk)?;
        terminal.flush()
    })
}

pub(crate) fn display_path(path: &Path) -> String {
    if let Some(home) = env::var_os("HOME") {
        if let Ok(relative) = path.strip_prefix(Path::new(&home)) {
            return format!("~/{}", relative.display());
        }
    }

    path.display().to_string()
}

pub(crate) fn normalize_paths(message: &str, home: &Path) -> String {
    let home = home.to_string_lossy();
    let home = home.trim_end_matches('/');

    if home.is_empty() {
        return message.to_owned();
    }

    let mut output = String::new();
    let mut remaining = message;

    while let Some(index) = remaining.find(home) {
        let absolute_index = message.len() - remaining.len() + index;
        let prefix = &message[..absolute_index];
        let prefix = prefix.strip_suffix("file://").unwrap_or(prefix);
        let starts_path = prefix.chars().next_back().is_none_or(|character| {
            character.is_whitespace()
                || matches!(
                    character,
                    '(' | '[' | '{' | '\'' | '"' | '`' | '=' | ':' | ',' | ';'
                )
        });
        output.push_str(&remaining[..index]);
        remaining = &remaining[index + home.len()..];

        let ends_home = remaining.chars().next().is_none_or(|character| {
            character == '/'
                || character.is_whitespace()
                || matches!(
                    character,
                    '\'' | '"' | '`' | ')' | ']' | '}' | ':' | ',' | ';'
                )
        });

        output.push_str(if starts_path && ends_home { "~" } else { home });
    }

    output.push_str(remaining);
    output
}

fn read_log_lines(path: &Path, home: &Path) -> io::Result<VecDeque<String>> {
    let existing = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };

    Ok(existing
        .lines()
        .map(|line| normalize_paths(line, home))
        .collect())
}

fn write_log_lines(path: &Path, mut lines: VecDeque<String>) -> io::Result<()> {
    while lines.len() > LOG_LIMIT {
        lines.pop_front();
    }

    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)?;

    for line in lines {
        writeln!(file, "{line}")?;
    }

    file.flush()
}

fn write_record(directory: &Path, home: &Path, message: &str) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let _lock = acquire_log_lock(&directory.join("cli.lock"))?;
    let path = directory.join("cli.log");
    let mut lines = read_log_lines(&path, home)?;
    let timestamp = Utc::now().format("[%Y-%m-%d %H:%M:%S]").to_string();

    for line in normalize_paths(message, home).lines() {
        lines.push_back(format!("{timestamp} {line}"));
    }

    write_log_lines(&path, lines)
}

pub(crate) fn command_message(message: &str) -> io::Result<()> {
    forward_command_output(io::Cursor::new(format!("{message}\n")))
}

static COMMAND_OUTPUT_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn forward_command_output(reader: impl BufRead) -> io::Result<()> {
    forward_command_output_to(reader, "terminal.log")
}

pub(crate) fn forward_command_output_to(reader: impl BufRead, log_name: &str) -> io::Result<()> {
    if env::var_os(OUTPUT_DELEGATED_ENV).as_deref() == Some(std::ffi::OsStr::new("1")) {
        // The capturing parent owns timestamping and log persistence.
        return forward_delegated_output(reader, &mut io::stdout());
    }

    drain_command_lines(reader, |line| {
        let message = String::from_utf8_lossy(line);
        let _guard = COMMAND_OUTPUT_LOCK
            .lock()
            .map_err(|_| io::Error::other("command output lock poisoned"))?;

        let home = env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is not set"))?;
        let home = Path::new(&home);
        let directory = home.join("github.com/loicbourgois/gravitle/cli/logs");
        let mut terminal = io::stdout().lock();

        write_output(&directory, home, log_name, &message, &mut terminal)
    })
}

fn drain_command_lines(
    reader: impl BufRead,
    mut emit: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    drain_command_output(reader, |chunk| {
        emit(chunk.strip_suffix(b"\n").unwrap_or(chunk))
    })
}

fn drain_command_output(
    mut reader: impl BufRead,
    mut emit: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let mut buffer = Vec::new();
    let mut first_error = None;

    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) => return Err(first_error.unwrap_or(error)),
        }

        if first_error.is_none() {
            if let Err(error) = emit(&buffer) {
                first_error = Some(error);
            }
        }
    }

    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn write_output(
    directory: &Path,
    home: &Path,
    log_name: &str,
    message: &str,
    terminal: &mut impl Write,
) -> io::Result<()> {
    fs::create_dir_all(directory)?;

    let message = message.strip_suffix('\r').unwrap_or(message);
    let output = format!(
        "{}\n",
        CommandLog::timestamped_message(&normalize_paths(message, home))
    );

    let destinations = [Some(log_name), (log_name != "cli.log").then_some("cli.log")];

    for name in destinations.into_iter().flatten() {
        let path = directory.join(name);
        let _lock = acquire_log_lock(&path.with_extension("lock"))?;

        if matches!(name, "cli.log" | "terminal.log") {
            let mut lines = read_log_lines(&path, home)?;
            lines.extend(output.lines().map(str::to_owned));
            write_log_lines(&path, lines)?;
        } else {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)?;

            file.write_all(output.as_bytes())?;
            file.flush()?;
        }
    }

    terminal.write_all(output.as_bytes())?;
    terminal.flush()
}
