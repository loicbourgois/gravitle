# Reasoning

Found one concrete mismatch between the global logging requirements and the supplied implementation.

# Executive summary

Input-read failures can write non-anonymized absolute paths to logs.

# Updates

## Absolute paths exposed in error logs

```sh
# file://./../../../../../gravitle/specifications/cli/README.md
# Paths
In logs, absolute paths should be formatted starting with a `~`, eg ~/github.com/loicbourgois/gravitle/README.md.

# file://./../../../../../gravitle/specifications/cli/commands/README.md
# Logs / Disk
in the `.log` file, the paths should be written as `~/...` not `/Users/<user>/...`
we want to anonymize the base of the path

# file://./../../../../../gravitle/cli/src/commands/review/mod.rs
# generate() — input-read error
"Could not read {field} input {input:?} (resolved to {}): {error}",
display_path(&source)

# run() — failure logging
let message = format!(
    "[ end ] {} failure: {error}",
    ResponseStatus::Error.symbol()
);
if log.message(&message).is_err() {

# Reason
An absolute input path such as /Users/alice/missing.rs is interpolated
verbatim through {input:?}, then included in the logged failure.
Formatting the separate resolved path does not anonymize this copy.
That behavior violates the required log-path format.

# Clarification
Are original input paths in error messages subject to the same required
anonymization, or is an exception intended?
```

# Status
REVIEW