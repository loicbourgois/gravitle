# Reasoning

The prepared-start flag bypasses all watcher startup flows. Run those flows unconditionally to satisfy the startup specification, and remove the obsolete flag from the development launcher. Existing change triggers and lint logging remain unchanged.

# Executive summary

- Always format, lint and install at watcher startup.
- Remove the development launcher's startup-bypass flag.

# Updates

## file://./../../../../gravitle/cli/scripts/watch.py

### Run every startup flow unconditionally

```python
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
                format_changed = any(
                    (
                        name in {"Cargo.toml", "scripts/format.sh"}
                        or name.startswith("src/")
                    )
                    and current.get(name) != previous.get(name)
                    for name in current.keys() | previous.keys()
                )
                lint_changed = any(
                    (
                        name in {"Cargo.toml", "scripts/lint.sh"}
                        or name.startswith("src/")
                    )
                    and current.get(name) != previous.get(name)
                    for name in current.keys() | previous.keys()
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
```

## file://./../../../../gravitle/cli/scripts/dev.py

### Remove the obsolete watcher startup flag

```python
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
```

# Status

REVIEW