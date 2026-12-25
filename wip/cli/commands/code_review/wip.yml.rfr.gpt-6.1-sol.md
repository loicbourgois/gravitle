# Reasoning
The code-review command duplicates `logging::display_path` exactly. Importing the existing helper removes duplicate path-formatting logic without changing behavior.


# Executive summary
- Reuse the shared path formatter; leave callers unchanged.
- No refactoring TODOs were present in the supplied files.
- Verified equivalence by inspection only; no code was run.


# Updates

## file://./../../../../../gravitle/cli/src/commands/code_review/mod.rs

### Replace the logging import
````rust
use crate::logging::{self, display_path};
````

### Delete this entire duplicate function
````rust
fn display_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME") {
        if let Ok(relative) = path.strip_prefix(Path::new(&home)) {
            return format!("~/{}", relative.display());
        }
    }

    path.display().to_string()
}
````

# Status
REVIEW