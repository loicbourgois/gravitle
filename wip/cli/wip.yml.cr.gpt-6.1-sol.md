# Reasoning

Watcher startup preserves historical warnings, although the supplied completion code already fixes their reported causes. Starting a new watcher should replace its log without suppressing new diagnostics.

Test output also exceeds the documented 100-line limit because only the shared CLI log is bounded.

# Executive summary

- Replace the watcher log when starting an inactive watcher.
- Bound terminal logs to 100 lines while preserving front-log behavior.
- No tests added or run.

# Updates

## file://./../../../gravitle/cli/scripts/watch.py

### Replace historical logs only when starting a new watcher

```python
def start(lock):
    if not try_lock(lock):
        print("Gravitle CLI watch is already active.")
        return 0

    # Replace the previous session's log before starting the worker.
    LOG_PATH.parent.mkdir(parents=True, exist_ok=True)
    LOG_PATH.write_text("", encoding="utf-8")

    process = subprocess.Popen(
        [
            "uv",
            "run",
            "--no-project",
            "python",
            "-u",
            str(Path(__file__).resolve()),
            "--worker-fd",
            str(lock.fileno()),
        ],
        cwd=CLI_DIR,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
        pass_fds=(lock.fileno(),),
    )

    # Management commands hold the control lock until this is published.
    lock.seek(0)
    lock.truncate()
    lock.write(str(process.pid))
    lock.flush()

    print(f"Started Gravitle CLI watch (PID {process.pid}).")
    print(f"Log: {format_log_paths(LOG_PATH)}")
    return 0
```

## file://./../../../gravitle/cli/src/logging.rs

### Apply documented retention to terminal logs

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
```

# Status

REVIEW