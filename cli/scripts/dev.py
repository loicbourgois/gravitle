#!/usr/bin/env python3

import argparse
import fcntl
import os
import select
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path
from collections import deque
import threading
from datetime import datetime, timezone
from watch import format_log_paths
import yaml


PROJECT_DIR = Path(__file__).resolve().parents[2]
CONFIG_PATH = PROJECT_DIR / "cli/src/config.yml"
CLI_LOG_PATH = PROJECT_DIR / "cli/logs/cli.log"
OUTPUT_LOCK = threading.Lock()
WATCH_SCRIPT = PROJECT_DIR / "cli/scripts/watch.sh"
STATE_DIR = (
    Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state")
    / "gravitle-cli"
)
CONTROL_PATH = STATE_DIR / "dev-control.lock"
WORKER_LOCK_PATH = STATE_DIR / "dev-worker.lock"
EVENT_FIFO = STATE_DIR / "dev-watch-events.fifo"
EVENT_FIFO_ENV = "GRAVITLE_WATCH_EVENT_FIFO"
SERVICES = ("front", "moonlighter_watch")
DOCKER_LOGS = {
    "front": PROJECT_DIR / "logs/front.log",
    "moonlighter_watch": PROJECT_DIR / "logs/moonlighter.log",
}
LOG_LIMIT = 100


def load_docker_log_limits():
    try:
        with CONFIG_PATH.open("r", encoding="utf-8") as stream:
            config = yaml.safe_load(stream)
    except yaml.YAMLError as error:
        raise ValueError(f"Invalid YAML in {CONFIG_PATH}: {error}") from error

    if not isinstance(config, dict):
        raise ValueError(f"{CONFIG_PATH} must contain a YAML mapping")

    settings = config.get("log_lines_in_file")
    if not isinstance(settings, dict):
        raise ValueError("log_lines_in_file must contain a mapping")

    limits = {}
    for service in SERVICES:
        key = f"docker_{service}"
        limit = settings.get(key)
        if type(limit) is not int or limit < 0:
            raise ValueError(
                f"log_lines_in_file.{key} must be a non-negative integer"
            )
        limits[service] = limit

    return limits


def log_message(
    message,
    *,
    log_path=None,
    stream=None,
    log_limit=LOG_LIMIT,
):
    timestamp = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    messages = format_log_paths(message).splitlines() or [""]
    output = "".join(f"{timestamp} {line}\n" for line in messages)
    destinations = [CLI_LOG_PATH]

    if log_path is not None and log_path not in destinations:
        destinations.append(log_path)

    with OUTPUT_LOCK:
        for path in destinations:
            path.parent.mkdir(parents=True, exist_ok=True)

            with path.with_suffix(".lock").open("a+") as lock:
                fcntl.flock(lock.fileno(), fcntl.LOCK_EX)

                try:
                    existing = path.read_text(
                        encoding="utf-8",
                        errors="replace",
                    )
                except FileNotFoundError:
                    existing = ""

                lines = deque(
                    (
                        format_log_paths(line) + "\n"
                        for line in existing.splitlines()
                    ),
                    maxlen=(
                        LOG_LIMIT if path == CLI_LOG_PATH else log_limit
                    ),
                )
                lines.extend(output.splitlines(keepends=True))

                with path.open("w", encoding="utf-8") as destination:
                    destination.writelines(lines)

        terminal = sys.stdout if stream is None else stream
        try:
            terminal.write(output)
            terminal.flush()
        except OSError:
            # A detached worker must keep logging after its terminal closes.
            pass


def forward_docker_log(process, service, log_limit):
    log_path = DOCKER_LOGS[service]
    log_path.parent.mkdir(parents=True, exist_ok=True)

    # Replace the previous session's history before following fresh logs.
    with log_path.open("w", encoding="utf-8"):
        pass

    for line in process.stdout:
        line = line.rstrip("\r\n")
        log_message(
            f"[{service}] {line}",
            log_path=log_path,
            log_limit=log_limit,
        )


def try_lock(stream):
    try:
        fcntl.flock(stream.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        return True
    except BlockingIOError:
        return False


def run_checked(command, *, env=None):
    with subprocess.Popen(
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
    ) as process:
        for line in process.stdout:
            log_message(line.rstrip("\r\n"))

        returncode = process.wait()

    if returncode:
        raise subprocess.CalledProcessError(returncode, command)


def stop_worker():
    with WORKER_LOCK_PATH.open("a+") as lock:
        if try_lock(lock):
            return

        lock.seek(0)
        pid = int(lock.read().strip())
        try:
            os.killpg(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass

        deadline = time.monotonic() + 10
        while not try_lock(lock):
            if time.monotonic() >= deadline:
                raise RuntimeError("Development log worker did not stop within 10 seconds")
            time.sleep(0.1)


def remove_fifo():
    try:
        EVENT_FIFO.unlink()
    except FileNotFoundError:
        pass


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
            process = subprocess.Popen(
                [
                    *compose,
                    "logs",
                    "--follow",
                    "--tail",
                    str(log_limits[service]),
                    "--no-color",
                    "--no-log-prefix",
                    service,
                ],
                cwd=PROJECT_DIR,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                encoding="utf-8",
                errors="replace",
                bufsize=1,
            )
            processes.append(process)
            worker = threading.Thread(
                target=forward_docker_log,
                args=(process, service, log_limits[service]),
            )
            worker.start()
            workers.append(worker)

        pending = b""
        while all(process.poll() is None for process in processes):
            ready, _, _ = select.select([fifo_fd], [], [], 0.2)
            if not ready:
                continue

            data = os.read(fifo_fd, 65536)
            if not data:
                continue

            pending += data
            while b"\n" in pending:
                line, pending = pending.split(b"\n", 1)
                log_message(
                    f"[watch] {line.decode('utf-8', errors='replace')}"
                )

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


def main():
    parser = argparse.ArgumentParser(
        description="Start Gravitle development services in the background."
    )
    parser.add_argument("--worker-fd", type=int, help=argparse.SUPPRESS)
    parser.add_argument("--fifo-fd", type=int, help=argparse.SUPPRESS)
    args = parser.parse_args()

    log_limits = load_docker_log_limits()

    if args.worker_fd is not None or args.fifo_fd is not None:
        if args.worker_fd is None or args.fifo_fd is None:
            parser.error("worker and FIFO descriptors must be supplied together")
        return run_worker(args.worker_fd, args.fifo_fd, log_limits)

    for program in ("docker", "bash", "zsh", "uv", "cargo", "rustup"):
        if shutil.which(program) is None:
            raise RuntimeError(f"Required executable not found: {program}")

    compose_file = PROJECT_DIR / "docker-compose.yml"
    install_script = PROJECT_DIR / "cli/scripts/install.sh"
    format_script = PROJECT_DIR / "cli/scripts/format.sh"
    lint_script = PROJECT_DIR / "cli/scripts/lint.sh"

    for path in (
        compose_file,
        WATCH_SCRIPT,
        PROJECT_DIR / "cli/scripts/watch.py",
        install_script,
        format_script,
        lint_script,
        PROJECT_DIR / "front/moonlighter/scripts/watch.dockerfile",
        PROJECT_DIR / "front/moonlighter/scripts/watch.sh",
        PROJECT_DIR / "front/moonlighter/scripts/build_dev.sh",
        PROJECT_DIR / "nginx/local.conf",
    ):
        if not path.is_file():
            raise RuntimeError(f"Required file is missing: {path}")

    compose = ["docker", "compose", "-f", str(compose_file)]
    STATE_DIR.mkdir(parents=True, exist_ok=True)

    with CONTROL_PATH.open("a+") as control:
        fcntl.flock(control.fileno(), fcntl.LOCK_EX)

        # Validate prerequisites before disrupting a running session.
        run_checked([*compose, "version"])
        run_checked(["docker", "info"])
        run_checked([*compose, "config", "--quiet"])

        stop_worker()
        run_checked(["zsh", str(WATCH_SCRIPT), "stop"])
        remove_fifo()
        run_checked([*compose, "rm", "--stop", "--force", *SERVICES])

        try:
            run_checked(["bash", str(format_script)])
            run_checked(["bash", str(lint_script)])
            run_checked(["zsh", str(install_script)])
            run_checked(
                [
                    *compose,
                    "up",
                    "--detach",
                    "--wait",
                    "--wait-timeout",
                    "60",
                    "--build",
                    *SERVICES,
                ]
            )

            pid = start_worker()
            watch_env = os.environ.copy()
            watch_env[EVENT_FIFO_ENV] = str(EVENT_FIFO)
            run_checked(["zsh", str(WATCH_SCRIPT), "start"], env=watch_env)
        except BaseException:
            # Preserve the original failure while attempting all cleanup.
            for cleanup in (
                lambda: run_checked(["zsh", str(WATCH_SCRIPT), "stop"]),
                stop_worker,
                remove_fifo,
                lambda: run_checked(
                    [*compose, "rm", "--stop", "--force", *SERVICES]
                ),
            ):
                try:
                    cleanup()
                except (
                    OSError,
                    RuntimeError,
                    ValueError,
                    subprocess.SubprocessError,
                ) as error:
                    log_message(
                        f"Gravitle dev cleanup: {error}",
                        stream=sys.stderr,
                    )
            raise

        log_message(f"Started development services (PID {pid}).")
        return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        log_message(f"Gravitle dev: {error}", stream=sys.stderr)
        sys.exit(1)