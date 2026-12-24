# Reasoning

While a multi-model command runs, completed responses must still reflect changed inputs or deleted files. The final dashboard must also be logged so disk output includes status changes observed while later actions ran.

# Executive summary

- Refresh every running command’s response status against current files and inputs.
- Save the complete final dashboard with timestamps.
- No tests or unrelated changes.

# Updates

## file://./../../../../../gravitle/cli/src/commands/batch/mod.rs

### Replace `Task::refresh`

Recalculate freshness before handling running responses. Missing or unchanged responses retain the spinner until execution finishes.

```rust
fn refresh(&mut self, finished: bool) {
    let oldest_response = self
        .responses
        .iter()
        .filter_map(|response| fingerprint(&response.path))
        .map(|(modified, _)| modified)
        .min();

    let mut newest_input: Option<SystemTime> = None;

    for (input, updated) in &mut self.inputs {
        let modified = fingerprint(input).map(|(modified, _)| modified);

        *updated = modified
            .zip(oldest_response)
            .is_some_and(|(input, response)| input > response);

        newest_input = newest_input.max(modified);
    }

    for response in &mut self.responses {
        let current = fingerprint(&response.path);

        response.mark = if !finished && (current.is_none() || current == response.before) {
            Mark::Working
        } else {
            match current {
                None => Mark::Execute,
                Some((modified, _)) if newest_input.is_some_and(|input| input > modified) => {
                    Mark::Refresh
                }
                Some(_) => fs::read_to_string(&response.path)
                    .ok()
                    .and_then(|contents| response_mark(&contents))
                    .unwrap_or(if finished {
                        Mark::Error
                    } else {
                        Mark::Working
                    }),
            }
        };
    }

    if !finished {
        return;
    }

    self.mark = if self
        .responses
        .iter()
        .any(|response| matches!(response.mark, Mark::Execute | Mark::Refresh))
    {
        Mark::Execute
    } else if self
        .responses
        .iter()
        .any(|response| response.mark == Mark::Error)
    {
        Mark::Error
    } else if self
        .responses
        .iter()
        .any(|response| response.mark == Mark::MissingContext)
    {
        Mark::MissingContext
    } else if self
        .responses
        .iter()
        .any(|response| response.mark == Mark::Review)
    {
        Mark::Review
    } else {
        Mark::Ok
    };
}
```

### Replace `execute_batch`

Refresh and log the full final view, rather than only logging individual actions as they finish.

```rust
fn execute_batch(
    log: &mut File,
    dry_run: bool,
    verbose: u8,
    reverse: bool,
    all: bool,
) -> Result<bool> {
    let mut invocation = "g batch".to_owned();

    if dry_run {
        invocation.push_str(" --dry-run");
    }

    if verbose > 0 {
        invocation.push_str(&format!(" -{}", "v".repeat(usize::from(verbose))));
    }

    if reverse {
        invocation.push_str(" -r");
    }

    if all {
        invocation.push_str(" -a");
    }

    write_log(log, &format!("[start] {invocation}"))?;

    let home = PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?);
    let config: Config = serde_yaml::from_str(include_str!("../../config.yml"))?;
    let mut tasks = plan(&home, &config)?;

    // Only -vv includes commands that were already OK when planned.
    if verbose < 2 {
        tasks.retain(|task| task.kind != Kind::Ok);
    }

    if !all {
        tasks.truncate(config.batch_max);
    }

    let limit = tasks
        .iter()
        .take_while(|task| task.kind != Kind::Ok)
        .count();

    // Reverse display only; execute highest-priority actions first.
    let selected: Vec<usize> = if reverse {
        tasks.reverse();
        (tasks.len() - limit..tasks.len()).rev().collect()
    } else {
        (0..limit).collect()
    };

    let mut dashboard = Dashboard::new(dry_run);
    let mut frame = 0;

    if dry_run {
        let output = render(&tasks, &home, frame, verbose, true);

        if !output.is_empty() {
            write_log(log, &output)?;
        }

        dashboard.draw(&output, true)?;
        return Ok(true);
    }

    if let Some(&index) = selected.first() {
        dashboard.focus = render(&tasks[..index], &home, frame, verbose, false)
            .lines()
            .count();
    }

    let initial = render(&tasks, &home, frame, verbose, false);

    if !initial.is_empty() {
        write_log(log, &initial)?;
    }

    dashboard.draw(&initial, false)?;

    for (position, &index) in selected.iter().enumerate() {
        refresh_tasks(&mut tasks, &home, &config);

        dashboard.focus = render(&tasks[..index], &home, frame, verbose, false)
            .lines()
            .count();

        if let Err(error) = perform(
            index,
            &mut tasks,
            &home,
            &config,
            &mut dashboard,
            &mut frame,
            verbose,
        ) {
            tasks[index].fail(error.to_string());
        }

        refresh_tasks(&mut tasks, &home, &config);

        let output = render(
            std::slice::from_ref(&tasks[index]),
            &home,
            frame,
            verbose,
            false,
        );

        if !output.is_empty() {
            write_log(log, &output)?;
        }

        if position + 1 < selected.len() {
            dashboard.draw(&render(&tasks, &home, frame, verbose, false), false)?;
        }
    }

    refresh_tasks(&mut tasks, &home, &config);

    let output = render(&tasks, &home, frame, verbose, false);

    if !output.is_empty() {
        write_log(log, &output)?;
    }

    dashboard.draw(&output, true)?;

    Ok(selected
        .iter()
        .all(|&index| tasks[index].mark != Mark::Error))
}
```

# Status

REVIEW