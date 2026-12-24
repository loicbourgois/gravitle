# Reasoning

The refactor command already produces the specified files. However, formatting, script, and test subprocesses use shared rolling logs rather than fresh per-command logs.

Reuse `CommandLog` for these commands, keeping both test suites in one log. No TODO markers were present. No tests were added or run.


# Executive summary

- Correct logging for `g format`, `g front`, `g up`, and `g test`.
- Preserve concurrent stdout/stderr draining.
- Leave refactor generation unchanged.


# Updates


## file://./../../../../../gravitle/cli/src/main.rs


### Route built-in subprocess commands through per-command logging

Replace these functions:

```rust
fn run_format() -> ExitCode {
    let Some(home) = env::var_os("HOME") else {
        eprintln!(
            "{}",
            logging::CommandLog::timestamped_message("Cannot format CLI: HOME is not set")
        );
        return ExitCode::FAILURE;
    };

    let cli_dir = PathBuf::from(home).join("github.com/loicbourgois/gravitle/cli");

    run_logged_commands("format", [format_command(&cli_dir)])
}

fn run_project_command(
    program: &str,
    prefix_args: &[&str],
    relative_path: &str,
    args: &[&str],
) -> ExitCode {
    let Some(home) = env::var_os("HOME") else {
        eprintln!(
            "{}",
            logging::CommandLog::timestamped_message("HOME is not set")
        );
        return ExitCode::FAILURE;
    };

    let project_dir = PathBuf::from(home).join("github.com/loicbourgois/gravitle");
    let command = project_command(&project_dir, program, prefix_args, relative_path, args);
    let command_name = std::path::Path::new(relative_path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("terminal");

    run_logged_commands(command_name, [command])
}

fn run_tests(suite: TestSuite) -> ExitCode {
    let Some(home) = env::var_os("HOME") else {
        let message = "Cannot run tests: HOME is not set";
        logging::record(message);
        eprintln!("{}", logging::CommandLog::timestamped_message(message));
        return ExitCode::FAILURE;
    };

    let cli_dir = PathBuf::from(home).join("github.com/loicbourgois/gravitle/cli");

    run_logged_commands("test", test_commands(&cli_dir, suite))
}
```


### Replace the subprocess logging helpers

Replace `run_logged_command` and remove `run_logged_command_to`. Add the shared runner below. It opens the command log once, so running both test suites does not discard the first suite’s output.

```rust
fn run_logged_commands(
    command_name: &str,
    commands: impl IntoIterator<Item = Command>,
) -> ExitCode {
    let mut log = match logging::CommandLog::open(command_name) {
        Ok(log) => log,
        Err(error) => {
            let message = format!("[ end ] failure: {error}");
            logging::record(&message);
            eprintln!("{}", logging::CommandLog::timestamped_message(&message));
            return ExitCode::FAILURE;
        }
    };

    let result = (|| -> io::Result<bool> {
        log.message(&format!("[start] g {command_name}"))?;

        let mut succeeded = true;

        for mut command in commands {
            let program = command.get_program().to_string_lossy().into_owned();

            match run_logged_command(&mut command, &mut log) {
                Ok(status) => {
                    succeeded &= status.success();
                    log.message(&format!("[ wip ] {program} exited with {status}"))?;
                }
                Err(error) => {
                    succeeded = false;
                    log.message(&format!(
                        "[ wip ] failed to run or log {program}: {error}"
                    ))?;
                }
            }
        }

        log.message(if succeeded {
            "[ end ] success"
        } else {
            "[ end ] failure"
        })?;

        Ok(succeeded)
    })();

    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            let message = format!("[ end ] failure: {error}");
            logging::record(&message);

            if log.message(&message).is_err() {
                eprintln!("{}", logging::CommandLog::timestamped_message(&message));
            }

            ExitCode::FAILURE
        }
    }
}

fn run_logged_command(
    command: &mut Command,
    log: &mut logging::CommandLog,
) -> io::Result<ExitStatus> {
    let mut child = command
        .env(logging::OUTPUT_DELEGATED_ENV, "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout = child.stdout.take().expect("stdout was piped");
    let stderr = child.stderr.take().expect("stderr was piped");
    let log = std::sync::Mutex::new(log);

    thread::scope(|scope| {
        let stdout_worker = scope.spawn(|| {
            logging::forward_command_output_to_log(BufReader::new(stdout), &log)
        });
        let stderr_worker = scope.spawn(|| {
            logging::forward_command_output_to_log(BufReader::new(stderr), &log)
        });

        let status = child.wait();

        let stdout_result = stdout_worker
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("stdout reader panicked")));
        let stderr_result = stderr_worker
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("stderr reader panicked")));

        let status = status?;
        stdout_result?;
        stderr_result?;
        Ok(status)
    })
}
```


## file://./../../../../../gravitle/cli/src/logging.rs


### Forward subprocess output into an existing command log

Add this function alongside the existing forwarding functions. It reuses the existing drain logic, which continues consuming output after a logging failure.

```rust
pub(crate) fn forward_command_output_to_log(
    reader: impl BufRead,
    log: &Mutex<&mut CommandLog>,
) -> io::Result<()> {
    drain_command_lines(reader, |line| {
        let message = String::from_utf8_lossy(line);
        let message = message.strip_suffix('\r').unwrap_or(message.as_ref());
        let mut log = log
            .lock()
            .map_err(|_| io::Error::other("command log lock poisoned"))?;

        log.message(message)
    })
}
```


# Status

REVIEW