# Reasoning

Both log writers duplicate line-limit enforcement, line serialization, and flushing. Share those operations while preserving existing file opening, truncation, locking, and error propagation.

# Executive summary

- Centralized the log-retention and writing policy in one private helper.
- No refactoring TODOs were present in the supplied files.
- Verification: source review only; code and tests were not run.

# Updates

## file://./../../../../../gravitle/cli/src/logging.rs

### Replace `write_command_log_message`

```rust
pub fn write_command_log_message(file: &mut File, message: &str) -> io::Result<()> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let normalize = |text: &str| match home.as_deref() {
        Some(home) => normalize_paths(text, home),
        None => text.to_owned(),
    };
    let message = normalize(message);

    let delegated =
        env::var_os(OUTPUT_DELEGATED_ENV).as_deref() == Some(std::ffi::OsStr::new("1"));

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

        write_recent_log_lines(file, lines)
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
```

### Replace `write_log_lines` and add `write_recent_log_lines`

```rust
fn write_log_lines(path: &Path, lines: VecDeque<String>) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)?;

    write_recent_log_lines(&mut file, lines)
}

fn write_recent_log_lines(file: &mut File, mut lines: VecDeque<String>) -> io::Result<()> {
    while lines.len() > LOG_LIMIT {
        lines.pop_front();
    }

    for line in lines {
        writeln!(file, "{line}")?;
    }

    file.flush()
}
```

# Status
REVIEW