# Reasoning
Linting and installation duplicate subprocess setup and output forwarding. A private helper centralizes that logic while preserving commands, logging, error handling, and return behavior.

# Executive summary
- Extract shared watcher script execution; retain existing wrappers and messages.
- No explicit refactoring TODOs were supplied.
- Code and tests were not run.

# Updates

## file://./../../../gravitle/cli/scripts/watch.py

### Replace `lint` with this helper and wrapper
````python
def _run_logged_script(shell, script):
    with subprocess.Popen(
        [shell, str(CLI_DIR / "scripts" / script)],
        cwd=CLI_DIR,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    ) as process:
        for line in process.stdout:
            log_message(line)

        return process.wait()


def lint():
    log_message("Linting the Gravitle CLI...")

    try:
        returncode = _run_logged_script("bash", "lint.sh")
    except OSError as error:
        log_message(f"Could not start linting: {error}")
        return

    if returncode:
        log_message("Lint failed; waiting for another change.")
    else:
        log_message("Lint completed.")
````

### Replace `install` to use the shared runner
````python
def install():
    log_message("Building and installing the Gravitle CLI...")

    try:
        returncode = _run_logged_script("zsh", "install.sh")
    except OSError as error:
        log_message(f"Could not start installation: {error}")
        return

    if returncode:
        log_message("Build/install failed; waiting for another change.")
    else:
        log_message("👀 watching ...")
````

# Status
REVIEW