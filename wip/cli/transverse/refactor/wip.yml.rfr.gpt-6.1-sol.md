# Reasoning
Both commands duplicate `logging::display_path` exactly. Reusing that existing helper removes redundant implementations without changing path formatting or public interfaces.

# Executive summary
- Replace two duplicate path-formatting functions with imports.
- Leave command-specific parsing, rendering, and logging behavior unchanged.
- No refactoring TODOs appear in the supplied files.
- Verification: source comparison only; code was not run.

# Updates

## file://./../../../../../gravitle/cli/src/commands/flag/mod.rs

### Reuse the shared path formatter
Replace `use crate::{logging, openrouter};` with:

````rust
use crate::{
    logging::{self, display_path},
    openrouter,
};
````

Delete the local `fn display_path(path: &Path) -> String` function entirely.

## file://./../../../../../gravitle/cli/src/commands/code_review/mod.rs

### Reuse the shared path formatter
Replace `use crate::logging;` with:

````rust
use crate::logging::{self, display_path};
````

Delete the local `fn display_path(path: &Path) -> String` function entirely.

# Status
REVIEW