# Reasoning

Review inputs, command routing, and output filenames already match the specifications. Per-command logs should retain the complete current run rather than silently discard earlier messages. Review failures should also be logged individually, consistent with `g code`.

# Executive summary

- Preserve complete per-run command logs.
- Show explicit failure statuses for review requests and command failures.

# Updates

## file://./../../../../../gravitle/cli/src/logging.rs

### Preserve every message in the current command log

Remove the now-unused `use std::io::Read;` import. Replace `write_command_log_message`; log creation still truncates the file at the beginning of each run.

```rust
pub fn write_command_log_message(
    file: &mut File,
    message: &str,
) -> io::Result<()> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let message = match home.as_deref() {
        Some(home) => normalize_paths(message, home),
        None => message.to_owned(),
    };

    let delegated = env::var_os(OUTPUT_DELEGATED_ENV).as_deref()
        == Some(std::ffi::OsStr::new("1"));

    if !delegated {
        record(&message);
    }

    let timestamped = CommandLog::timestamped_message(&message);

    FileExt::lock_exclusive(file)?;

    let result = (|| -> io::Result<()> {
        file.seek(io::SeekFrom::End(0))?;
        writeln!(file, "{timestamped}")?;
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

## file://./../../../../../gravitle/cli/src/commands/code_review/mod.rs

### Mark command failures consistently with `g code`

```rust
pub fn run(path: &str) -> ExitCode {
    let mut log = match CommandLog::open() {
        Ok(log) => log,
        Err(error) => {
            eprintln!(
                "{}",
                timestamped_message(&format!(
                    "[ end ] {} failure: {error}",
                    ResponseStatus::Error.symbol()
                ))
            );
            return ExitCode::FAILURE;
        }
    };

    match generate(Path::new(path), &mut log) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let message = format!(
                "[ end ] {} failure: {error}",
                ResponseStatus::Error.symbol()
            );
            if log.message(&message).is_err() {
                eprintln!("{}", timestamped_message(&message));
            }
            ExitCode::FAILURE
        }
    }
}
```

### Log each failed model request before reporting aggregate failure

```rust
fn generate_responses(
    path: &Path,
    models: &[Model],
    prompt: &str,
    log: &mut CommandLog,
) -> Result<()> {
    std::thread::scope(|scope| -> Result<()> {
        let mut workers = Vec::with_capacity(models.len());

        for model in models {
            let route = format!("{}/{}/{}", model.provider, model.model, model.reasoning);
            let route = match &model.router {
                Some(router) => format!("{router}/{route}"),
                None => route,
            };

            log.message(&format!("[ wip ] asking {route}"))?;

            let worker = scope.spawn(move || generate_response(path, model, prompt));
            workers.push((model, worker));
        }

        let mut failures = Vec::new();

        for (model, worker) in workers {
            match worker
                .join()
                .unwrap_or_else(|_| Err("Request worker panicked".to_owned()))
            {
                Ok((response_path, status)) => {
                    log.message(&format!(
                        "[ wip ] {} {}",
                        status.symbol(),
                        display_path(&response_path)
                    ))?;

                    if matches!(status, ResponseStatus::Error) {
                        failures.push(format!(
                            "{}: response reports ERROR or has an unparseable status",
                            model.short_name()
                        ));
                    }
                }
                Err(error) => {
                    let failure = format!("{}: {error}", model.short_name());
                    log.message(&format!(
                        "[ wip ] {} {failure}",
                        ResponseStatus::Error.symbol()
                    ))?;
                    failures.push(failure);
                }
            }
        }

        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("\n").into())
        }
    })
}
```

# Status

REVIEW