# Reasoning

One naming mismatch affects pilot #05’s output. Its navigation implementation was not supplied, so compliance with the advanced-navigation requirement cannot be assessed.

# Executive summary

Pilot #05’s statistics file omits the required filename kind.

# Updates

## file://./../../../../gravitle/autopilot/src/evaluate.rs — Statistics filename omits kind

```sh
# file://./../../../../gravitle/specifications/autopilot/README.md
# Output
naming: output/{test_id}/{autopilot_id}_{kind}.{extension}

# file://./../../../../gravitle/autopilot/src/evaluate.rs
# evaluate — statistics output
let directory = output.join(&case.id);
fs::create_dir_all(&directory)?;
fs::write(
    directory.join(format!("{}.yaml", autopilot.id())),
    serde_yaml::to_string(&stats)?,
)?;

# file://./../../../../gravitle/autopilot/src/autopilot.rs
# Autopilot::id
Self::Gpt => "05",

# Reason
# Pilot #05 produces output/{test_id}/05.yaml, whereas the stated naming
# convention requires a kind component between the ID and extension.

# Clarification
# Are statistics YAML files exempt from the stated naming convention?
# If not, what kind identifier should statistics files use?
```

# Status
REVIEW