# Reasoning

The supplied implementation matches the specifications:
- Runs `front`, `moonlighter_watch`, and the custom watcher while blocking in the foreground.
- Serializes repeated invocations, stops the previous session, and starts replacements.
- Forwards each component’s logs through one output path.
- Retains the configured 100 Docker log lines in the required files.
- Configures nginx access logs as `GET {code} {path}`.

No TODO markers are present in the supplied code.

# Executive summary

- No implementation changes needed.
- No tests added.

# Updates

None.

# Status

OK