# Reasoning

Refactor generation currently reads logs beyond the specified implementation/rules inputs, and its prompt limits cleanup to substantial duplication. Remove that extra input dependency and align the prompt with general behavior-preserving cleanup.

Output filenames, model handling, and command logging remain unchanged. No actionable TODO markers were found. Validation is limited to code inspection; the supplied lint log is empty.

# Executive summary

- Stop reading and embedding logs during refactor generation.
- Allow justified cleanup beyond duplication removal.
- No tests added or run.

# Updates

## file://./../../../../../gravitle/cli/src/commands/refactor/mod.rs

### Generate prompts from implementation and rules only

```rust
fn generate(path: &Path, log: &mut CommandLog) -> Result<()> {
    log.message(&format!("[start] g refactor {}", path.display()))?;

    let document: Value = serde_yaml::from_str(&fs::read_to_string(path)?)?;

    if !document.is_object() {
        return Err("WIP YAML must be a mapping".into());
    }

    let models = strings(&document, "models", true)?
        .iter()
        .map(|value| Model::parse(value))
        .collect::<Result<Vec<_>>>()?;

    if models.is_empty() {
        return Err("models must contain at least one model".into());
    }

    let mut output_names = HashSet::new();
    for model in &models {
        if !output_names.insert(model.short_name().to_owned()) {
            return Err(format!(
                "Models have colliding response filenames: {}",
                model.short_name()
            )
            .into());
        }
    }

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut implementation = String::new();

    for input in strings(&document, "implementation", false)? {
        let source = base.join(input.strip_prefix("file://").unwrap_or(&input));
        let contents = fs::read_to_string(&source).map_err(|error| {
            format!(
                "Could not read implementation input {input:?} (resolved to {}): {error}",
                source.display()
            )
        })?;

        let fence = "`".repeat(
            contents
                .split(|character| character != '`')
                .map(str::len)
                .max()
                .unwrap_or(0)
                .max(2)
                + 1,
        );

        implementation.push_str(&format!(
            "## implementation: {input}\n\n{fence}\n{contents}\n{fence}\n\n"
        ));
    }

    let rules = strings(&document, "rules", false)?.join("\n");
    let prompt = render_prompt(
        include_str!("prompt.md"),
        &[
            ("{files_implementation}", implementation.as_str()),
            ("{rules}", rules.as_str()),
        ],
    );
    let prompt_path = appended_path(path, ".rfp.md");

    fs::write(&prompt_path, &prompt)?;
    log.message(&format!("[ wip ] writing {}", prompt_path.display()))?;

    std::thread::scope(|scope| -> Result<()> {
        let mut workers = Vec::with_capacity(models.len());

        for model in &models {
            let route = format!("{}/{}/{}", model.provider, model.model, model.reasoning);
            let route = match &model.router {
                Some(router) => format!("{router}/{route}"),
                None => route,
            };

            log.message(&format!("[ wip ] asking {route}"))?;

            let prompt = &prompt;
            let worker = scope.spawn(move || {
                let response = model.call(prompt).map_err(|error| error.to_string())?;
                let status = ResponseStatus::parse(&response);
                let response_path = appended_path(path, &format!(".rfr.{}.md", model.short_name()));

                fs::write(&response_path, response).map_err(|error| {
                    format!("Could not write {}: {error}", response_path.display())
                })?;

                Ok::<(PathBuf, ResponseStatus), String>((response_path, status))
            });

            workers.push((model, worker));
        }

        let mut failures = Vec::new();

        for (model, worker) in workers {
            match worker
                .join()
                .unwrap_or_else(|_| Err("Request worker panicked".to_owned()))
            {
                Ok((response_path, status)) => {
                    log.message(&format!(
                        "[ wip ] {} {}",
                        status.symbol(),
                        response_path.display()
                    ))?;

                    if matches!(status, ResponseStatus::Error) {
                        failures.push(format!(
                            "{}: response reports ERROR or has an unparseable status",
                            model.short_name()
                        ));
                    }
                }
                Err(error) => {
                    failures.push(format!("{}: {error}", model.short_name()));
                }
            }
        }

        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("\n").into())
        }
    })?;

    log.message("[ end ] success")?;
    Ok(())
}
```

## file://./../../../../../gravitle/cli/src/commands/refactor/prompt.md

### Align cleanup scope and remove log instructions

`````markdown
# Context

Clean up the supplied implementation to improve readability and maintainability.
Make only justified, behavior-preserving changes.
If no cleanup is needed, make no changes and briefly explain why.

- Preserve existing behavior and public interfaces. Extract shared logic only when doing so makes the code easier to understand and maintain.
- Review the remaining refactoring TODOs. Address those that fit this scope, and briefly explain why any others were left unresolved.
- Limit proposed changes to the supplied implementation files. Do not introduce unrelated features, speculative optimizations, or tests unless explicitly requested.

Summarize the concrete changes and why they improve maintainability. State what, if anything, you verified by running the code.

Only write actual changes, with enough context to apply them.
Give complete functions, not fragments.
Do not format the response as a git diff.
Preserve supplied file paths, using file:// paths in headings.
Use code fences longer than any backtick sequence in the replacement content.

Return a terse Markdown document.

If no update is needed, write `None.` under `# Updates`.

Always end with `# Status` followed by exactly one of:
- `MISSING CONTEXT`: required context is missing.
- `REVIEW`: changes are proposed.
- `OK`: no changes are needed.

# Output template

````md
# Reasoning
<brief justification for the changes>


# Executive summary
<concise bullet points>


# Updates


## <file://...>


### <change>
```<language>
<complete replacement code>
```

# Status
<status>
````

# Implementation

{files_implementation}

# Specific rules

{rules}
`````

# Status

REVIEW