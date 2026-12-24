# Reasoning

Log exclusions apply to declared inputs, but the WIP file is added separately as a freshness dependency. If that file is listed under `logs`, it can incorrectly appear as `[recent]`. Apply the exclusion to this implicit input too.


# Executive summary

- Exclude the WIP file from freshness checks when it is listed under `logs`.
- Preserve existing validation, ordering, and verbosity behavior.


# Updates


## file://./../../../../../gravitle/cli/src/commands/status/mod.rs


### Apply log exclusions to the implicit WIP input

```rust
fn inspect_wip(path: &Path, config: &Config, verbose: bool) -> Result<BTreeMap<Tag, Vec<String>>> {
    let document: Value = serde_yaml::from_str(&fs::read_to_string(path)?)?;

    if !document.is_object() {
        return Err("WIP YAML must be a mapping".into());
    }

    let mut issues = Vec::new();
    let models = collect_models(&document, &mut issues);

    let fields: BTreeSet<String> = config
        .commands
        .iter()
        .flat_map(|command| command.inputs.iter().cloned())
        .chain(["rules".to_owned(), "logs".to_owned()])
        .collect();

    let mut sections = BTreeMap::new();

    for field in fields {
        let values = strings(&document, &field, field == "implementation", &mut issues);
        sections.insert(field, values);
    }

    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let inputs = collect_inputs(base, &sections, &mut issues);

    if !issues.is_empty() {
        return Ok(BTreeMap::from([(
            Tag::Repair,
            issues
                .into_iter()
                .map(|issue| format!("    {issue}"))
                .collect(),
        )]));
    }

    let wip_source = fs::canonicalize(path)?;
    let wip_modified = if sections["logs"]
        .iter()
        .any(|entry| input_path(base, entry) == wip_source)
    {
        None
    } else {
        Some(fs::metadata(path)?.modified()?)
    };

    let mut groups = BTreeMap::new();

    for command in &config.commands {
        let mut command_inputs = BTreeMap::new();

        if let Some(modified) = wip_modified {
            command_inputs.insert(path.to_path_buf(), modified);
        }

        for field in command.inputs.iter().map(String::as_str).chain(["rules"]) {
            if field == "logs" {
                continue;
            }

            if let Some(files) = inputs.get(field) {
                for input in files {
                    command_inputs.insert(input.path.clone(), input.modified);
                }
            }
        }

        inspect_command(
            path,
            command,
            &models,
            &command_inputs,
            verbose,
            &mut groups,
        );
    }

    Ok(groups)
}
```


# Status

REVIEW