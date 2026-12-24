# Reasoning

Command logs currently discard earlier entries after 100 lines, losing output from the current run. Startup already replaces the previous run’s log, so remove only the within-run truncation.

# Executive summary

- Preserve complete command logs without changing timestamps, path anonymization, or terminal output.

# Updates

## file://./../../../../../gravitle/cli/src/logging.rs

### Preserve all log entries from the current run

```rust
pub fn write_command_log_message(
    file: &mut File,
    message: &str,
) -> io::Result<()> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let normalize = |text: &str| match home.as_deref() {
        Some(home) => normalize_paths(text, home),
        None => text.to_owned(),
    };
    let message = normalize(message);

    let delegated = env::var_os(OUTPUT_DELEGATED_ENV).as_deref()
        == Some(std::ffi::OsStr::new("1"));

    if !delegated {
        record(&message);
    }

    let timestamped = CommandLog::timestamped_message(&message);

    FileExt::lock_exclusive(file)?;

    let result = (|| -> io::Result<()> {
        file.rewind()?;

        let mut existing = String::new();
        file.read_to_string(&mut existing)?;

        let mut lines: VecDeque<String> =
            existing.lines().map(normalize).collect();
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
```

# Status

REVIEW