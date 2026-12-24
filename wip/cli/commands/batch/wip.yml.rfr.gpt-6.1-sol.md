# Reasoning
Centralize identical YAML-list validation and single-pass prompt substitution. Keep local helper signatures and call sites unchanged through thin adapters; preserve error messages and substitution behavior.

# Executive summary
- Remove duplicated helper implementations across commands.
- Leave command-specific parsing, formatting, and execution unchanged.
- No refactoring TODOs were present in the supplied files.
- Reviewed statically; no code or tests were run.

# Updates

## file://./../../../../../gravitle/cli/src/commands/mod.rs

### Replace file with module declarations and shared helpers
````rust
pub mod batch;
pub mod code;
pub mod code_review;
pub mod flag;
pub mod refactor;
pub mod review;
pub mod status;
pub mod todo;

use serde_json::Value;

fn yaml_strings(
    document: &Value,
    field: &str,
    required: bool,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let Some(value) = document.get(field) else {
        return if required {
            Err(format!("Missing YAML field: {field}").into())
        } else {
            Ok(Vec::new())
        };
    };

    let entries = value
        .as_array()
        .ok_or_else(|| format!("{field} must be a list"))?;

    entries
        .iter()
        .map(|entry| {
            entry
                .as_str()
                .filter(|entry| !entry.trim().is_empty())
                .map(str::to_owned)
                .ok_or_else(|| format!("{field} entries must be nonempty strings").into())
        })
        .collect()
}

fn render_prompt(template: &str, replacements: &[(&str, &str)]) -> String {
    let mut rendered = String::new();
    let mut remaining = template;

    // Scan the template only; inserted values are never substituted again.
    while let Some(index) = remaining.find('{') {
        rendered.push_str(&remaining[..index]);
        remaining = &remaining[index..];

        if let Some(&(placeholder, value)) = replacements
            .iter()
            .find(|&&(placeholder, _)| remaining.starts_with(placeholder))
        {
            rendered.push_str(value);
            remaining = &remaining[placeholder.len()..];
        } else {
            rendered.push('{');
            remaining = &remaining[1..];
        }
    }

    rendered.push_str(remaining);
    rendered
}
````

## file://./../../../../../gravitle/cli/src/commands/batch/mod.rs

### Replace `strings`
````rust
fn strings(document: &serde_json::Value, field: &str, required: bool) -> Result<Vec<String>> {
    super::yaml_strings(document, field, required)
}
````

## file://./../../../../../gravitle/cli/src/commands/code/mod.rs

### Replace `strings` and `render_prompt` in their existing locations
````rust
fn strings(document: &Value, field: &str, required: bool) -> Result<Vec<String>> {
    super::yaml_strings(document, field, required)
}

fn render_prompt(template: &str, replacements: &[(&str, &str)]) -> String {
    super::render_prompt(template, replacements)
}
````

## file://./../../../../../gravitle/cli/src/commands/refactor/mod.rs

### Replace `strings` and `render_prompt` in their existing locations
````rust
fn strings(document: &Value, field: &str, required: bool) -> Result<Vec<String>> {
    super::yaml_strings(document, field, required)
}

fn render_prompt(template: &str, replacements: &[(&str, &str)]) -> String {
    super::render_prompt(template, replacements)
}
````

## file://./../../../../../gravitle/cli/src/commands/review/mod.rs

### Replace `strings` and `render_prompt` in their existing locations
````rust
fn strings(document: &Value, field: &str, required: bool) -> Result<Vec<String>> {
    super::yaml_strings(document, field, required)
}

fn render_prompt(template: &str, replacements: &[(&str, &str)]) -> String {
    super::render_prompt(template, replacements)
}
````

# Status
REVIEW