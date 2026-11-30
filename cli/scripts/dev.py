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

PROJECT_DIR = Path(__file__).resolve().parents[2]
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


def forward_docker_log(process, service):
    log_path = DOCKER_LOGS[service]
    log_path.parent.mkdir(parents=True, exist_ok=True)
    lines = deque(maxlen=LOG_LIMIT)

    # Each follower begins with Docker's last 100 lines, so replace any
    # previous snapshot rather than replaying it alongside the new one.
    with log_path.open("w", encoding="utf-8"):
        pass

    for line in process.stdout:
        line = line.rstrip("\r\n")
        lines.append(line + "\n")
        with log_path.open("w", encoding="utf-8") as stream:
            stream.writelines(lines)
        print(f"[{service}] {line}", flush=True)






def try_lock(stream):
    try:
        fcntl.flock(stream.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        return True
    except BlockingIOError:
        return False


def run_checked(command, *, env=None):
    subprocess.run(
        command,
        cwd=PROJECT_DIR,
        check=True,
        stdin=subprocess.DEVNULL,
        env=env,
    )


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


def run_worker(lock_fd, fifo_fd):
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
                    "100",
                    "--no-color",
                    "--no-log-prefix",
                    service,
                ],
                cwd=PROJECT_DIR,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                text=True,
                encoding="utf-8",
                errors="replace",
                bufsize=1,
            )
            processes.append(process)
            worker = threading.Thread(
                target=forward_docker_log,
                args=(process, service),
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
                print(
                    f"[watch] {line.decode('utf-8', errors='replace')}",
                    flush=True,
                )

        return next(
            (process.returncode or 1 for process in processes
             if process.poll() is not None),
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
                sys.executable,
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

    if args.worker_fd is not None or args.fifo_fd is not None:
        if args.worker_fd is None or args.fifo_fd is None:
            parser.error("worker and FIFO descriptors must be supplied together")
        return run_worker(args.worker_fd, args.fifo_fd)

    for program in ("docker", "zsh", "uv", "cargo", "rustup"):
        if shutil.which(program) is None:
            raise RuntimeError(f"Required executable not found: {program}")

    compose_file = PROJECT_DIR / "docker-compose.yml"
    install_script = PROJECT_DIR / "cli/scripts/install.sh"

    for path in (
        compose_file,
        WATCH_SCRIPT,
        PROJECT_DIR / "cli/scripts/watch.py",
        install_script,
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
                except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
                    print(f"Gravitle dev cleanup: {error}", file=sys.stderr)
            raise

        print(f"Started development services (PID {pid}).", flush=True)
        return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        print(f"Gravitle dev: {error}", file=sys.stderr)
        sys.exit(1)