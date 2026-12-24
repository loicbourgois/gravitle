# Reasoning
The batch planner had one ordering deviation from the specification: a missing response (`❔`) was ranked the same as a stale response/execution (`🔄`). The spec orders `review/missing` before `exec`, so missing responses must share the review priority, while only stale-input refreshes move to the exec priority. Updated `Task::priority` to distinguish missing responses from refresh-only execution tasks.

# Executive summary
- Missing-response tasks now use the review/missing priority band.
- Refresh-only execution tasks remain in the exec priority band.
- No unrelated behavior changed.

# Updates


## file://./../../../../../gravitle/cli/src/commands/batch/mod.rs


### `Task::priority`
```rust
    fn priority(&self) -> u8 {
        if self.kind == Kind::Repair {
            return if self
                .repairs
                .iter()
                .any(|repair| repair.starts_with("[invalid]"))
            {
                0
            } else {
                1
            };
        }

        if self.kind == Kind::Ok {
            return 8;
        }

        let priority = match self.command.as_str() {
            "flag" => 2,
            "code" => 4,
            "refactor" => 6,
            _ => unreachable!("only supported commands are planned"),
        };

        let missing_response = self
            .responses
            .iter()
            .any(|response| response.mark == Mark::Execute);

        priority + u8::from(self.kind == Kind::Execute && !missing_response)
    }
```

# Status

REVIEW