# Reasoning

Code-review error fallbacks call `timestamped_message` directly, bypassing normal log-path anonymization. Normalize paths in the shared formatter so fallback messages also use `~/...`.

# Executive summary

- Anonymize home-directory paths in timestamped fallback messages.
- Preserve UTC timestamps and multiline formatting.

# Updates

## file://./../../../../../gravitle/cli/src/logging.rs

### Normalize paths in `CommandLog::timestamped_message`

Replace this method within `impl CommandLog`:

```rust
pub fn timestamped_message(message: &str) -> String {
    let message = match env::var_os("HOME") {
        Some(home) => normalize_paths(message, Path::new(&home)),
        None => message.to_owned(),
    };
    let timestamp = Utc::now().format("[%Y-%m-%d %H:%M:%S]").to_string();

    message
        .split('\n')
        .map(|line| format!("{timestamp} {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}
```

# Status

REVIEW