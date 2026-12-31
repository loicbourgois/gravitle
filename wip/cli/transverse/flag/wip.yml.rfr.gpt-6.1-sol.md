# Reasoning
Three commands duplicate the existing `openrouter::call_openai` implementation. Delegating to it preserves request settings, validation, formatting, and errors while removing redundant maintenance points.

# Executive summary
- Reuse the existing OpenAI helper in `code`, `code_review`, and `review`.
- Remove imports made unnecessary by that delegation.
- No refactoring TODOs appear in the supplied files.
- Verification: compared implementations statically; no code was run.

# Updates

## file://./../../../../../gravitle/cli/src/commands/code/mod.rs

### Replace the serde_json and std imports
````rust
use serde_json::Value;
use std::{
    collections::HashSet,
    error::Error,
    ffi::OsString,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};
````

### Replace Model::call
````rust
    fn call(&self, prompt: &str) -> Result<String> {
        if self.router.as_deref() == Some("openrouter") {
            return crate::openrouter::call_openrouter_routed(
                &crate::openrouter::openrouter_api_key()?,
                &self.provider,
                &self.model,
                &self.reasoning,
                prompt,
            );
        }

        crate::openrouter::call_openai(&self.model, &self.reasoning, prompt)
    }
````

## file://./../../../../../gravitle/cli/src/commands/code_review/mod.rs

### Replace the serde_json and std imports
````rust
use serde_json::Value;
use std::{
    collections::HashSet,
    error::Error,
    ffi::OsString,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};
````

### Replace Model::call
````rust
    fn call(&self, prompt: &str) -> Result<String> {
        if self.router.as_deref() == Some("openrouter") {
            return crate::openrouter::call_openrouter_routed(
                &crate::openrouter::openrouter_api_key()?,
                &self.provider,
                &self.model,
                &self.reasoning,
                prompt,
            );
        }

        crate::openrouter::call_openai(&self.model, &self.reasoning, prompt)
    }
````

## file://./../../../../../gravitle/cli/src/commands/review/mod.rs

### Replace the serde_json and std imports
````rust
use serde_json::Value;
use std::{
    collections::HashSet,
    error::Error,
    ffi::OsString,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};
````

### Replace Model::call
````rust
    fn call(&self, prompt: &str) -> Result<String> {
        if self.router.as_deref() == Some("openrouter") {
            return crate::openrouter::call_openrouter_routed(
                &crate::openrouter::openrouter_api_key()?,
                &self.provider,
                &self.model,
                &self.reasoning,
                prompt,
            );
        }

        crate::openrouter::call_openai(&self.model, &self.reasoning, prompt)
    }
````

# Status
REVIEW