# Reasoning
Initial response construction duplicated the status precedence already implemented by `Response::refresh`. Reusing that logic reduces the chance of the two paths diverging. Other similar command runners were left unchanged because their logging and symbol formatting differ; no explicit refactoring TODO comments were present.

# Executive summary
- Centralized initial response-mark calculation through `Response::refresh`.
- Normalized `Task::new` formatting and removed a redundant type annotation.
- Did not run the code; verified the refactoring by branch-by-branch inspection only.

# Updates

## file://./../../../../../gravitle/cli/src/commands/batch/response.rs

### Reuse refresh logic during construction
```rust
    pub fn new(path: PathBuf, newest_input: Option<SystemTime>) -> Self {
        let mut response = Self {
            path,
            before: None,
            mark: Mark::Error,
            opened: false,
        };

        // Non-generating refresh always replaces the placeholder mark and
        // applies the same status precedence used for subsequent refreshes.
        response.refresh(newest_input, false);
        response
    }
```

## file://./../../../../../gravitle/cli/src/commands/batch/task.rs

### Normalize constructor formatting
```rust
    pub fn new(
        path: PathBuf,
        command: String,
        kind: Kind,
        paths: Vec<PathBuf>,
        repairs: Vec<String>,
        inputs: Vec<(PathBuf, bool)>,
    ) -> Self {
        let newest_input = inputs
            .iter()
            .filter_map(|(path, _)| fingerprint(path))
            .map(|(modified, _)| modified)
            .max();

        let responses = paths
            .into_iter()
            .map(|path| Response::new(path, newest_input))
            .collect();

        let mark = match kind {
            Kind::Repair => Mark::Repair,
            Kind::Execute => Mark::Execute,
            Kind::Ok => Mark::Ok,
            Kind::Review => responses_mark(&responses),
        };

        Self {
            path,
            command,
            kind,
            repairs,
            inputs,
            responses,
            mark,
            error: None,
        }
    }
```

# Status
REVIEW