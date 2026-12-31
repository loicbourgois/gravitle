# Reasoning
Separate route validation from filename-collision detection, removing mutation from a match guard while preserving model order and diagnostics. Other similar-looking code has different validation or logging behavior and remains unchanged.

# Executive summary
- Made model collection read as sequential validation steps.
- No refactoring TODO markers appear in the supplied files.
- Reviewed statically; no code or tests were run.

# Updates

## file://./../../../../../gravitle/cli/src/commands/status/mod.rs

### Replace `collect_models`
````rust
fn collect_models(document: &Value, issues: &mut Vec<String>) -> Vec<String> {
    let routes = strings(document, "models", true, issues);
    let mut models = Vec::new();
    let mut output_names = BTreeSet::new();

    for route in routes {
        let Some(short) = model_short_name(&route) else {
            issues.push(format!(
                "[invalid] `.models` contains an unsupported route: {route}"
            ));
            continue;
        };

        if !output_names.insert(short.to_owned()) {
            issues.push(format!(
                "[invalid] `.models` has colliding response filenames: {short}"
            ));
            continue;
        }

        models.push(short.to_owned());
    }

    models
}
````

# Status
REVIEW