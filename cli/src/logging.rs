#[cfg(test)]
#[path = "logging_test.rs"]
mod tests;

use chrono::Utc;
use fs2::FileExt;
use std::{
    collections::VecDeque,
    env,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

const LOG_LIMIT: usize = 100;

pub const OUTPUT_DELEGATED_ENV: &str = "GRAVITLE_CLI_OUTPUT_DELEGATED";

pub(crate) enum ResponseStatus {
    Error,
    MissingContext,
    Review,
    Ok,
}

pub(crate) fn unwrap_response_fences(response: &str) -> &str {
    let mut contents = response.trim();

    loop {
        let opening = contents.bytes().take_while(|byte| *byte == b'`').count();
        let closing = contents
            .bytes()
            .rev()
            .take_while(|byte| *byte == b'`')
            .count();

        if opening == 0 || closing == 0 || opening + closing > contents.len() {
            break;
        }

        contents = contents[opening..contents.len() - closing].trim();

        if let Some((language, body)) = contents.split_once('\n') {
            if matches!(language.trim(), "md" | "markdown") {
                contents = body.trim();
            }
        }
    }

    contents
}

impl ResponseStatus {
    pub(crate) fn parse(response: &str) -> Self {
        let status = unwrap_response_fences(response)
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

    pub(crate) fn symbol(&self) -> &'static str {
        match self {
            Self::Error => "❌",
            Self::MissingContext => "⚠️",
            Self::Review => "👀",
            Self::Ok => "✅",
        }
    }

    pub(crate) fn padded_symbol(&self) -> String {
        let symbol = self.symbol();
        let width = unicode_width::UnicodeWidthStr::width(symbol);
        let padding = " ".repeat(2usize.saturating_sub(width));

        format!("{symbol}{padding}")
    }
}

fn is_output_delegated() -> bool {
    env::var_os(OUTPUT_DELEGATED_ENV).as_deref() == Some(std::ffi::OsStr::new("1"))
}

pub struct CommandLog {
    file: File,
    home: PathBuf,
}

pub(crate) struct FileCommandLog {
    file: File,
}

impl FileCommandLog {
    pub(crate) fn open(command: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            file: open_command_log_file(command)?,
        })
    }

    pub(crate) fn message(&mut self, message: &str) -> io::Result<()> {
        write_command_log_message(&mut self.file, message)
    }
}

pub fn open_command_log_file(command: &str) -> Result<File, Box<dyn std::error::Error>> {
    Ok(CommandLog::open(command)?.file)
}

pub fn write_command_log_message(file: &mut File, message: &str) -> io::Result<()> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let message = match home.as_deref() {
        Some(home) => normalize_paths(message, home),
        None => message.to_owned(),
    };
    let delegated = is_output_delegated();

    if !delegated {
        record(&message);
    }

    let timestamped = timestamped_message(&message);
    persist_command_log_message(file, &timestamped, home.as_deref())?;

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

fn persist_command_log_message(
    file: &mut File,
    timestamped: &str,
    home: Option<&Path>,
) -> io::Result<()> {
    FileExt::lock_exclusive(file)?;

    let write_result = rewrite_command_log(file, timestamped, home);
    // Attempt to unlock even if rewriting failed; preserve the write error.
    let unlock_result = FileExt::unlock(file);

    write_result?;
    unlock_result
}

fn rewrite_command_log(file: &mut File, timestamped: &str, home: Option<&Path>) -> io::Result<()> {
    file.rewind()?;

    let mut existing = String::new();
    file.read_to_string(&mut existing)?;

    let mut lines: Vec<String> = existing
        .lines()
        .map(|line| match home {
            Some(home) => normalize_paths(line, home),
            None => line.to_owned(),
        })
        .collect();
    lines.extend(timestamped.lines().map(str::to_owned));

    file.rewind()?;
    file.set_len(0)?;

    for line in lines {
        writeln!(file, "{line}")?;
    }

    file.flush()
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

fn cli_log_directory(home: &Path) -> PathBuf {
    home.join("github.com/loicbourgois/gravitle/cli/logs")
}

pub(crate) fn reset_command_logs(names: &[&str]) -> io::Result<()> {
    if is_output_delegated() {
        return Ok(());
    }

    let home = env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is not set"))?;
    let directory = cli_log_directory(Path::new(&home));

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

fn log_timestamp() -> String {
    Utc::now().format("[%Y-%m-%d %H:%M:%S]").to_string()
}

pub(crate) fn normalize_message_paths(message: &str) -> String {
    match env::var_os("HOME") {
        Some(home) => normalize_paths(message, Path::new(&home)),
        None => message.to_owned(),
    }
}

pub(crate) fn timestamped_message(message: &str) -> String {
    let message = normalize_message_paths(message);
    let timestamp = log_timestamp();

    message
        .split('\n')
        .map(|line| format!("{timestamp} {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

impl CommandLog {
    pub fn open(command: &str) -> io::Result<Self> {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("HOME is not set"))?;
        let directory = home.join("github.com/loicbourgois/gravitle/logs/commands");

        fs::create_dir_all(&directory)?;
        let file = create_command_log_file(&directory, command)?;

        Ok(Self { file, home })
    }

    pub fn message(&mut self, message: &str) -> io::Result<()> {
        write_command_log_message(&mut self.file, &normalize_paths(message, &self.home))
    }

    pub fn timestamped_message(message: &str) -> String {
        crate::logging::timestamped_message(message)
    }
}

pub(crate) fn record(message: &str) {
    if is_output_delegated() {
        return;
    }
    let Some(home) = env::var_os("HOME") else {
        return;
    };
    let home = Path::new(&home);
    let directory = cli_log_directory(home);
    let _ = write_record(&directory, home, message);
}

fn forward_delegated_output(reader: impl BufRead, terminal: &mut impl Write) -> io::Result<()> {
    drain_command_output(reader, |chunk| {
        let _guard = lock_command_output()?;

        terminal.write_all(chunk)?;
        terminal.flush()
    })
}

fn home_relative_path(path: &Path, home: &Path) -> String {
    for (levels, ancestor) in home.ancestors().enumerate() {
        if let Ok(suffix) = path.strip_prefix(ancestor) {
            let mut relative = PathBuf::from("~");

            for _ in 0..levels {
                relative.push("..");
            }

            if !suffix.as_os_str().is_empty() {
                relative.push(suffix);
            }

            return relative.display().to_string();
        }
    }

    path.display().to_string()
}

pub(crate) fn display_path(path: &Path) -> String {
    if let Some(home) = env::var_os("HOME") {
        return home_relative_path(path, Path::new(&home));
    }

    path.display().to_string()
}

fn is_absolute_path_start(prefix: &str, remaining: &str) -> bool {
    let path_prefix = prefix.strip_suffix("file://").unwrap_or(prefix);
    let starts_path = path_prefix.chars().next_back().is_none_or(|character| {
        character.is_whitespace()
            || matches!(
                character,
                '(' | '[' | '{' | '\'' | '"' | '`' | '=' | ':' | ',' | ';'
            )
    });
    let starts_url = prefix.ends_with(':') && remaining.starts_with("//");

    starts_path && !starts_url
}

fn is_nginx_request_target(prefix: &str) -> bool {
    prefix
        .strip_suffix(' ')
        .and_then(|prefix| prefix.rsplit_once("[front] GET "))
        .is_some_and(|(_, code)| code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_digit()))
}

pub(crate) fn normalize_paths(message: &str, home: &Path) -> String {
    fn ends_path(character: char) -> bool {
        character.is_whitespace()
            || matches!(
                character,
                '\'' | '"' | '`' | ')' | ']' | '}' | ':' | ',' | ';'
            )
    }

    let home_text = home.to_string_lossy();
    let home_prefix = home_text.trim_end_matches('/');
    let mut output = String::with_capacity(message.len());
    let mut remaining = message;

    while let Some(index) = remaining.find('/') {
        let absolute_index = message.len() - remaining.len() + index;
        let prefix = &message[..absolute_index];

        output.push_str(&remaining[..index]);
        remaining = &remaining[index..];

        if !is_absolute_path_start(prefix, remaining) {
            output.push('/');
            remaining = &remaining[1..];
            continue;
        }

        if is_nginx_request_target(prefix) {
            let end = remaining
                .find(char::is_whitespace)
                .unwrap_or(remaining.len());
            output.push_str(&remaining[..end]);
            remaining = &remaining[end..];
            continue;
        }

        if !home_prefix.is_empty() {
            if let Some(suffix) = remaining.strip_prefix(home_prefix) {
                if suffix
                    .chars()
                    .next()
                    .is_none_or(|character| character == '/' || ends_path(character))
                {
                    output.push('~');
                    remaining = suffix;
                    continue;
                }
            }
        }

        let end = remaining.find(ends_path).unwrap_or(remaining.len());
        let path = Path::new(&remaining[..end]);

        output.push_str(&home_relative_path(path, home));
        remaining = &remaining[end..];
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
    let timestamp = log_timestamp();

    for line in normalize_paths(message, home).lines() {
        lines.push_back(format!("{timestamp} {line}"));
    }

    write_log_lines(&path, lines)
}

pub(crate) fn command_message(message: &str) -> io::Result<()> {
    forward_command_output(io::Cursor::new(format!("{message}\n")))
}

static COMMAND_OUTPUT_LOCK: Mutex<()> = Mutex::new(());

fn lock_command_output() -> io::Result<std::sync::MutexGuard<'static, ()>> {
    COMMAND_OUTPUT_LOCK
        .lock()
        .map_err(|_| io::Error::other("command output lock poisoned"))
}

pub(crate) fn forward_command_output(reader: impl BufRead) -> io::Result<()> {
    forward_command_output_to(reader, "terminal.log")
}

pub(crate) fn forward_command_output_to(reader: impl BufRead, log_name: &str) -> io::Result<()> {
    if is_output_delegated() {
        // The capturing parent owns timestamping and log persistence.
        return forward_delegated_output(reader, &mut io::stdout());
    }

    drain_command_lines(reader, |line| {
        let message = String::from_utf8_lossy(line);
        let _guard = lock_command_output()?;

        let home = env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is not set"))?;
        let home = Path::new(&home);
        let directory = cli_log_directory(home);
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

fn create_command_log_file(directory: &Path, command: &str) -> io::Result<File> {
    static NEXT_LOG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let (temporary, file) = loop {
        let sequence = NEXT_LOG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temporary = directory.join(format!(".{command}.{}.{sequence}.tmp", std::process::id()));

        match OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&temporary)
        {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    };

    // Earlier runs retain separate handles and cannot modify this run's log.
    if let Err(error) = fs::rename(&temporary, directory.join(format!("{command}.log"))) {
        drop(file);
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }

    Ok(file)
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

        // Keep draining after an emit failure so a piped child does not block
        // on unread output, while preserving the first error for the caller.
        if first_error.is_none() {
            first_error = emit(&buffer).err();
        }
    }

    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn write_output_log(directory: &Path, home: &Path, log_name: &str, output: &str) -> io::Result<()> {
    let path = directory.join(log_name);
    let _lock = acquire_log_lock(&path.with_extension("lock"))?;

    if matches!(log_name, "cli.log" | "terminal.log") {
        let mut lines = read_log_lines(&path, home)?;
        lines.extend(output.lines().map(str::to_owned));
        write_log_lines(&path, lines)
    } else {
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;

        file.write_all(output.as_bytes())?;
        file.flush()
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
    let output = format!("{}\n", timestamped_message(&normalize_paths(message, home)));

    write_output_log(directory, home, log_name, &output)?;

    if log_name != "cli.log" {
        write_output_log(directory, home, "cli.log", &output)?;
    }

    terminal.write_all(output.as_bytes())?;
    terminal.flush()
}
