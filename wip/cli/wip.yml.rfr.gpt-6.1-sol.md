# Reasoning
The watcher repeats both snapshot comparisons and the shared Cargo/source trigger for formatting and linting. Computing these once makes the rebuild rules easier to maintain without changing execution order or public interfaces.

# Executive summary
- Compute changed filenames once per detected change.
- Share the Cargo/source trigger while retaining separate format and lint script triggers.
- No refactoring TODOs were present in the supplied files.
- Code was not run; verification was limited to static review.

# Updates

## file://./../../../gravitle/cli/scripts/watch.py

### Replace `watch`

````python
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
                rust_inputs_changed = (
                    "Cargo.toml" in changed_names
                    or any(name.startswith("src/") for name in changed_names)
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
````

# Status
REVIEW