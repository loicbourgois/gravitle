# Reasoning
Centralize the identical subprocess configuration used for checked commands and Docker log followers. Keep their distinct output handling and cleanup unchanged.


# Executive summary
- Share working-directory, pipe, encoding, and buffering configuration.
- Leave the session-worker launch separate because its process settings differ.
- No refactoring TODOs were present in the supplied files.
- Verification: static review only; code was not run.


# Updates

## file://./../../../../../gravitle/cli/scripts/dev.py

### Add `_start_captured_process` before `run_checked`; replace `run_checked`

````python
def _start_captured_process(command, *, env=None):
    return subprocess.Popen(
        command,
        cwd=PROJECT_DIR,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        bufsize=1,
        env=env,
    )


def run_checked(command, *, env=None):
    with _start_captured_process(command, env=env) as process:
        for line in process.stdout:
            log_message(line.rstrip("\r\n"))

        returncode = process.wait()

    if returncode:
        raise subprocess.CalledProcessError(returncode, command)
````

### Replace `run_worker` to use the shared subprocess configuration

````python
def run_worker(lock_fd, fifo_fd, log_limits):
    os.set_inheritable(lock_fd, False)
    os.set_inheritable(fifo_fd, False)

    compose = [
        "docker",
        "compose",
        "-f",
        str(PROJECT_DIR / "docker-compose.yml"),
    ]
    processes = []
    workers = []

    def terminate(_signum, _frame):
        raise SystemExit(0)

    signal.signal(signal.SIGTERM, terminate)

    try:
        for service in SERVICES:
            process = _start_captured_process(
                [
                    *compose,
                    "logs",
                    "--follow",
                    "--tail",
                    str(log_limits[service]),
                    "--no-color",
                    "--no-log-prefix",
                    service,
                ]
            )
            processes.append(process)
            worker = threading.Thread(
                target=forward_docker_log,
                args=(process, service, log_limits[service]),
            )
            worker.start()
            workers.append(worker)

        _forward_watch_events(fifo_fd, processes)

        return next(
            (
                process.returncode or 1
                for process in processes
                if process.poll() is not None
            ),
            1,
        )
    finally:
        for process in processes:
            if process.poll() is None:
                process.terminate()
        for process in processes:
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        for worker in workers:
            worker.join()
        os.close(fifo_fd)
        os.close(lock_fd)
````

# Status
REVIEW