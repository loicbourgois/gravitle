# Reasoning

Logs currently retain previous runs, and `g watch` is missing. Centralized output capture covers command output and help without changing individual command implementations. Completion output remains usable shell source.

No TODO markers appear in the supplied files.

# Executive summary

- Add `g watch start|status|stop`.
- Replace participating logs at each top-level invocation.
- Capture command output while preserving completions and background development logging.
- Invoke the development Python worker through `uv`.
- No tests added or run.

# Updates

## file://./../../../gravitle/cli/src/main.rs

### Add the watcher command

Add this variant to `Commands`, before `Wip`:

```rust
    /// Manage background rebuilding of the CLI.
    Watch {
        #[arg(value_enum, default_value = "start")]
        action: WatchAction,
    },
```

Add its argument type:

```rust
#[derive(Clone, Copy, ValueEnum)]
enum WatchAction {
    Start,
    Status,
    Stop,
}

impl WatchAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Status => "status",
            Self::Stop => "stop",
        }
    }
}
```

### Capture top-level command output and initialize fresh logs

Development retains its existing terminal connection because its detached worker already persists output. Other commands execute through the existing delegated-output pipeline.

```rust
fn main() -> ExitCode {
    let parsed = Cli::try_parse();

    if !logging::output_is_delegated() {
        let log_name = match &parsed {
            Ok(Cli {
                command: Commands::Front,
            }) => "front.log",
            Ok(Cli {
                command: Commands::Completions { .. },
            }) => "completions.log",
            _ => "terminal.log",
        };

        if let Err(error) = logging::reset_run_logs(log_name) {
            eprintln!("Cannot initialize CLI logs: {error}");
            return ExitCode::FAILURE;
        }

        if !matches!(
            &parsed,
            Ok(Cli {
                command: Commands::Dev,
            })
        ) {
            return run_captured_cli(log_name);
        }
    }

    let cli = parsed.unwrap_or_else(|error| {
        logging::record(&error.to_string());
        error.exit()
    });

    let command_name = match &cli.command {
        Commands::Batch { .. } => "batch",
        Commands::Up => "up",
        Commands::Code {
            command: Some(CodeCommand::Review { .. }),
            ..
        } => "code review",
        Commands::Code { .. } => "code",
        Commands::Front => "front",
        Commands::Flag { .. } => "flag",
        Commands::Format => "format",
        Commands::Test { .. } => "test",
        Commands::Refactor { .. } => "refactor",
        Commands::Review { .. } => "review",
        Commands::Dev => "dev",
        Commands::Todo { .. } => "todo",
        Commands::Completions { .. } => "completions",
        Commands::Watch { .. } => "watch",
        Commands::Wip { .. } => "wip status",
    };

    let invocation = get_invocation(&cli, command_name);

    logging::record(&format!("Started {invocation}"));

    let result = match cli.command {
        Commands::Batch {
            dry_run,
            verbose,
            reverse,
            all,
        } => commands::batch::run(dry_run, verbose, reverse, all),
        Commands::Completions { shell } => {
            let shell = match shell {
                CompletionShell::Bash => Shell::Bash,
                CompletionShell::Zsh => Shell::Zsh,
                CompletionShell::Fish => Shell::Fish,
            };
            generate(shell, &mut Cli::command(), "g", &mut std::io::stdout());
            ExitCode::SUCCESS
        }
        Commands::Dev => run_dev(),
        Commands::Flag { path } => commands::flag::run(&path),
        Commands::Todo { spec_file } => run_todo(&spec_file),
        Commands::Refactor { path } => commands::refactor::run(&path),
        Commands::Review { specification } => run_review(&specification),
        Commands::Up => run_script("bash", "scripts/up.sh", &[]),
        Commands::Front => run_script("bash", "scripts/front.sh", &[]),
        Commands::Code { path, command } => match (path, command) {
            (None, Some(CodeCommand::Review { path })) => commands::code_review::run(&path),
            (Some(path), None) => commands::code::run(&path),
            _ => unreachable!("clap requires either a path or a code subcommand"),
        },
        Commands::Format => run_format(),
        Commands::Test { suite } => run_tests(suite),
        Commands::Watch { action } => {
            run_script("zsh", "cli/scripts/watch.sh", &[action.as_str()])
        }
        Commands::Wip {
            command: WipCommand::Status { verbose },
        } => commands::status::run(verbose),
    };

    logging::record(&format!(
        "Finished {invocation}: {}",
        if result == ExitCode::SUCCESS {
            "success"
        } else {
            "failure"
        }
    ));

    result
}

fn run_captured_cli(log_name: &str) -> ExitCode {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let invocation = std::iter::once("g".to_owned())
        .chain(
            arguments
                .iter()
                .map(|argument| argument.to_string_lossy().into_owned()),
        )
        .collect::<Vec<_>>()
        .join(" ");

    logging::record(&format!("Started {invocation}"));

    let result = env::current_exe().and_then(|executable| {
        let mut command = Command::new(executable);
        command.args(&arguments);
        run_logged_command_to(&mut command, log_name)
    });

    let result = match result {
        Ok(status) => exit_code_from_status(status),
        Err(error) => {
            let message = format!("Failed to run or log {invocation}: {error}");
            if logging::forward_command_output_to(
                io::Cursor::new(format!("{message}\n")),
                log_name,
            )
            .is_err()
            {
                eprintln!("{message}");
            }
            ExitCode::FAILURE
        }
    };

    logging::record(&format!(
        "Finished {invocation}: {}",
        if result == ExitCode::SUCCESS {
            "success"
        } else {
            "failure"
        }
    ));

    result
}
```

### Delegate nested output persistence to the development logger

```rust
fn run_dev() -> ExitCode {
    let Some(home) = env::var_os("HOME") else {
        eprintln!("Cannot run development services: HOME is not set");
        return ExitCode::FAILURE;
    };

    let project_dir = PathBuf::from(home).join("github.com/loicbourgois/gravitle");

    let mut command = Command::new("uv");
    command
        .args(["run", "--no-project", "--with", "pyyaml", "python", "-u"])
        .arg(project_dir.join("cli/scripts/dev.py"))
        .env(logging::OUTPUT_DELEGATED_ENV, "1")
        .current_dir(&project_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    // Wait for initialization, not for the detached log worker's output.
    match command.status() {
        Ok(status) => exit_code_from_status(status),
        Err(error) => {
            let message = format!("Failed to run development services: {error}");
            logging::record(&message);
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
```

## file://./../../../gravitle/cli/src/logging.rs

### Reset participating logs once per top-level invocation

```rust
pub(crate) fn output_is_delegated() -> bool {
    env::var_os(OUTPUT_DELEGATED_ENV).as_deref() == Some(std::ffi::OsStr::new("1"))
}

pub(crate) fn reset_run_logs(log_name: &str) -> io::Result<()> {
    let home = env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is not set"))?;
    let directory = PathBuf::from(home).join("github.com/loicbourgois/gravitle/cli/logs");

    fs::create_dir_all(&directory)?;

    let _guard = COMMAND_OUTPUT_LOCK
        .lock()
        .map_err(|_| io::Error::other("command output lock poisoned"))?;

    for name in ["cli.log", log_name] {
        let path = directory.join(name);
        let _lock = acquire_log_lock(&path.with_extension("lock"))?;
        File::create(path)?;
    }

    Ok(())
}
```

### Avoid duplicate records from captured child processes

```rust
pub(crate) fn record(message: &str) {
    if output_is_delegated() {
        return;
    }

    let Some(home) = env::var_os("HOME") else {
        return;
    };
    let home = Path::new(&home);
    let directory = home.join("github.com/loicbourgois/gravitle/cli/logs");

    // Logging is best-effort and must not change command behavior.
    let _ = write_record(&directory, home, message);
}
```

### Persist completion output without adding terminal timestamps

```rust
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
        let mut lines = read_log_lines(&path, home)?;

        lines.extend(output.lines().map(str::to_owned));
        write_log_lines(&path, lines)?;
    }

    if log_name == "completions.log" {
        writeln!(terminal, "{message}")?;
    } else {
        terminal.write_all(output.as_bytes())?;
    }

    terminal.flush()
}
```

## file://./../../../gravitle/cli/scripts/dev.py

### Launch the detached Python worker through `uv`

```python
def start_worker():
    remove_fifo()
    os.mkfifo(EVENT_FIFO, 0o600)
    fifo_fd = os.open(EVENT_FIFO, os.O_RDWR | os.O_NONBLOCK)
    lock = WORKER_LOCK_PATH.open("a+")
    process = None

    try:
        if not try_lock(lock):
            raise RuntimeError("Development log worker is already active")

        process = subprocess.Popen(
            [
                "uv",
                "run",
                "--no-project",
                "--with",
                "pyyaml",
                "python",
                "-u",
                str(Path(__file__).resolve()),
                "--worker-fd",
                str(lock.fileno()),
                "--fifo-fd",
                str(fifo_fd),
            ],
            cwd=PROJECT_DIR,
            stdin=subprocess.DEVNULL,
            stdout=None,
            stderr=None,
            start_new_session=True,
            pass_fds=(lock.fileno(), fifo_fd),
        )
        lock.seek(0)
        lock.truncate()
        lock.write(str(process.pid))
        lock.flush()
        return process.pid
    except BaseException:
        if process is not None:
            process.terminate()
            process.wait()
        remove_fifo()
        raise
    finally:
        os.close(fifo_fd)
        lock.close()
```

## file://./../../../gravitle/cli/documentation/commands.yml

### Update logging descriptions and document the watcher

Replace these entries under `g`; retain the other entries.

```yaml
  front: Run ~/github.com/loicbourgois/gravitle/scripts/front.sh; stream output to the terminal and fresh cli/logs/front.log and cli/logs/cli.log files.
  test:
    _description: Run CLI tests from any directory; defaults to all. Replace cli/logs/terminal.log and cli/logs/cli.log at startup, then stream timestamped output to the terminal and both files, retaining the latest 100 lines.
    all: Run both Rust and Python tests; fail if either suite fails.
    python: Discover *_test.py in cli/scripts through uv.
    rust: Run cargo test using cli/Cargo.toml.
  watch:
    _description: Manage background CLI rebuilding; defaults to start.
    start: Start cli/scripts/watch.sh in the background; successful builds install g and completions.
    status: Show whether the CLI watcher is active.
    stop: Stop the CLI watcher and its running build helpers.
```

## file://./../../../gravitle/cli/README.md

### Replace the watcher instructions with CLI commands

````md
## CLI watcher

```sh
g watch
g watch status
g watch stop
```
````

# Status

REVIEW