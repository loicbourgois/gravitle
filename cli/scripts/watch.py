#!/usr/bin/env python3

import argparse
import fcntl
import hashlib
import os
from pathlib import Path
import signal
import subprocess
import sys
import re
import time
from collections import deque
from datetime import datetime, timezone
import traceback
import errno


CLI_DIR = Path(__file__).resolve().parent.parent
STATE_DIR = (
    Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state")
    / "gravitle-cli"
)
LOCK_PATH = STATE_DIR / "watch.lock"
CONTROL_PATH = STATE_DIR / "watch-control.lock"
LOG_PATH = CLI_DIR / "logs" / "watch.log"
LOG_LIMIT = 100
EVENT_FIFO_ENV = "GRAVITLE_WATCH_EVENT_FIFO"


def stop_process_group(lock):
    if try_lock(lock):
        return False

    lock.seek(0)
    pid = int(lock.read().strip())
    if pid <= 1:
        raise ValueError(f"Invalid worker process group: {pid}")

    def signal_group(signum):
        try:
            os.killpg(pid, signum)
        except ProcessLookupError:
            pass

    signal_group(signal.SIGTERM)

    deadline = time.monotonic() + 10
    while not try_lock(lock):
        if time.monotonic() >= deadline:
            break
        time.sleep(0.1)

    # Releasing the worker lock does not guarantee its helpers have exited.
    signal_group(signal.SIGKILL)

    deadline = time.monotonic() + 5
    while not try_lock(lock):
        if time.monotonic() >= deadline:
            raise TimeoutError(
                f"Worker process group {pid} did not release its lock "
                "after SIGKILL"
            )
        time.sleep(0.1)

    return True


def publish_event(line):
    fifo = os.environ.get(EVENT_FIFO_ENV)
    if not fifo:
        return

    try:
        fd = os.open(fifo, os.O_WRONLY | os.O_NONBLOCK)
    except OSError as error:
        if error.errno in (errno.ENOENT, errno.ENXIO):
            return
        raise

    try:
        data = line.encode("utf-8", errors="replace")
        limit = os.fpathconf(fd, "PC_PIPE_BUF")
        message = data[: max(0, limit - 1)].rstrip(b"\n") + b"\n"

        # Wait for capacity rather than failing when the FIFO is full.
        # Messages remain within PIPE_BUF so concurrent writes are atomic.
        os.set_blocking(fd, True)
        os.write(fd, message)
    except BrokenPipeError:
        # The development log reader may stop before the watcher does.
        pass
    finally:
        os.close(fd)


def format_log_paths(message):
    home = str(Path.home())
    message = re.sub(
        r"""((?:^|[\s('"`=:,;\[{}])(?:file://)?)"""
        + re.escape(home)
        + r"""(?=/|$|[\s)'"`:,;\]}])""",
        lambda match: match.group(1) + "~",
        str(message),
    )

    def normalize_absolute_path(match):
        prefix = match.group("prefix")
        path = match.group("path")

        # Preserve URLs rather than interpreting their slashes as paths.
        if prefix.endswith(":") and path.startswith("//"):
            return match.group(0)

        relative = os.path.relpath(path, home)
        replacement = "~" if relative == "." else f"~/{relative}"
        return prefix + replacement

    return re.sub(
        r"""(?P<prefix>(?:^|[\s('"`=:,;\[{}])(?:file://)?)"""
        r"""(?P<path>/[^\s)'"`:,;\]}]*)""",
        normalize_absolute_path,
        message,
    )


def _run_logged_script(
    shell,
    script_name,
    *,
    start_error,
    failure_message,
    success_message,
):
    try:
        with subprocess.Popen(
            [shell, str(CLI_DIR / "scripts" / script_name)],
            cwd=CLI_DIR,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
        ) as process:
            for line in process.stdout:
                log_message(line)
            returncode = process.wait()
    except OSError as error:
        log_message(f"{start_error}: {error}")
        return

    log_message(failure_message if returncode else success_message)


def format_():
    _run_logged_script(
        "bash",
        "format.sh",
        start_error="Could not start format",
        failure_message="format failed; waiting for another change.",
        success_message="format completed.",
    )


def lint():
    _run_logged_script(
        "bash",
        "lint.sh",
        start_error="Could not start linting",
        failure_message="Lint failed; waiting for another change.",
        success_message="Lint completed.",
    )


def log_message(message):
    LOG_PATH.parent.mkdir(parents=True, exist_ok=True)

    try:
        with LOG_PATH.open("r", encoding="utf-8", errors="replace") as stream:
            lines = deque(
                (format_log_paths(line) for line in stream),
                maxlen=LOG_LIMIT,
            )
    except FileNotFoundError:
        lines = deque(maxlen=LOG_LIMIT)
    events = []
    for line in format_log_paths(message).splitlines():
        timestamp = datetime.now(timezone.utc).isoformat(
            timespec="seconds"
        ).replace("+00:00", "Z")
        event = f"{timestamp} {line}\n"
        lines.append(event)
        events.append(event)
    with LOG_PATH.open("w", encoding="utf-8") as stream:
        stream.writelines(lines)
    for event in events:
        publish_event(event)


def try_lock(stream):
    try:
        fcntl.flock(stream.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return False
    return True


def snapshot():
    entries = {}

    for root, directories, files in os.walk(CLI_DIR):
        directories[:] = [
            name
            for name in directories
            if name not in {".git", "__pycache__"}
            and not (
                Path(root) == CLI_DIR
                and name in {"target", "logs"}
            )
        ]

        for name in files:
            if (
                name == ".git"
                or name.endswith((".pyc", ".pyo"))
                or is_generated_todo_output(name)
            ):
                continue

            path = Path(root) / name
            try:
                metadata = path.stat()
                digest = hashlib.sha256(path.read_bytes()).digest()
            except FileNotFoundError:
                # Editors can replace or delete files during a scan.
                continue

            entries[str(path.relative_to(CLI_DIR))] = (
                metadata.st_mode,
                digest,
            )

    return entries


def install():
    log_message("Building and installing the Gravitle CLI...")

    _run_logged_script(
        "zsh",
        "install.sh",
        start_error="Could not start installation",
        failure_message="Build/install failed; waiting for another change.",
        success_message="👀 watching ...",
    )


def watch(lock_fd):
    # Only this process should retain the lifetime lock, not build helpers.
    os.set_inheritable(lock_fd, False)

    try:
        previous = snapshot()

        format_()
        lint()
        install()

        while True:
            time.sleep(0.5)
            current = snapshot()

            if current != previous:
                changed_names = {
                    name
                    for name in current.keys() | previous.keys()
                    if current.get(name) != previous.get(name)
                }
                rust_inputs_changed = any(
                    name == "Cargo.toml" or name.startswith("src/")
                    for name in changed_names
                )
                format_changed = (
                    rust_inputs_changed or "scripts/format.sh" in changed_names
                )
                lint_changed = (
                    rust_inputs_changed or "scripts/lint.sh" in changed_names
                )

                # Preserve edits made during formatting, linting, or installation.
                previous = current

                if format_changed:
                    format_()

                if lint_changed:
                    lint()

                install()
    except Exception:
        log_message(traceback.format_exc())
        raise
    finally:
        os.close(lock_fd)


def is_generated_todo_output(name):
    return (
        name.endswith(".t.p.md")
        or re.search(r"\.t\.r\.[^/]+\.md\Z", name) is not None
    )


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


def status(lock):
    if try_lock(lock):
        print("Gravitle CLI watch is inactive.")
        return 1

    lock.seek(0)
    print(f"Gravitle CLI watch is active (PID {lock.read().strip()}).")
    print(f"Log: {format_log_paths(LOG_PATH)}")
    return 0


def stop(lock):
    if stop_process_group(lock):
        print("Stopped Gravitle CLI watch.")
    else:
        print("Gravitle CLI watch is already inactive.")
    return 0


def main():
    parser = argparse.ArgumentParser(
        description="Manage background rebuilding of the Gravitle CLI."
    )
    parser.add_argument(
        "action",
        nargs="?",
        choices=("start", "status", "stop"),
        default="start",
    )
    parser.add_argument("--worker-fd", type=int, help=argparse.SUPPRESS)
    args = parser.parse_args()

    if args.worker_fd is not None:
        watch(args.worker_fd)
        return 0

    STATE_DIR.mkdir(parents=True, exist_ok=True)

    # Serialize management commands, including publication of the worker PID.
    with CONTROL_PATH.open("a+") as control:
        fcntl.flock(control.fileno(), fcntl.LOCK_EX)

        with LOCK_PATH.open("a+") as lock:
            return {
                "start": start,
                "status": status,
                "stop": stop,
            }[args.action](lock)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError) as error:
        print(f"Gravitle CLI watch: {error}", file=sys.stderr)
        sys.exit(1)