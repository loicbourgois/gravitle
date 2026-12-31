# Reasoning

Reviewed the supplied specifications. Two concrete conflicts were found: one in `viz` rendering rules, one in `g batch` change-detection rules for log files.

# Executive summary

- `viz`: Link rendering requires visible circles, while styles `03x`/`004` require no strict circles / no clear particle demarcation.
- `g batch`: Adding any file to the wip is said to invalidate responses, while log files are said to be ignored for change detection.

# Updates

## Link circle rendering vs gradient styles

```sh
# file://./../../../../../gravitle/specifications/viz/README.md
# section Render engine > Link
circles shown: core, core(link), copper

# file://./../../../../../gravitle/specifications/viz/README.md
# section Render engine > Styles > 03x
we don't want strict circles, we want each particle to flow into each other

# file://./../../../../../gravitle/specifications/viz/README.md
# section Render engine > Styles > 004
no clear particle demarcation

# Reason
The Link section requires visible circles for the link material. Styles `03x` and `004` require the opposite: no strict circles and no clear particle demarcation. These cannot both hold for those styles unless the styles override the Link rule, which is not stated.

# Clarification
Do styles `03x` and `004` override the Link `circles shown` rule?
If yes, where is that precedence specified?
If no, which rendering requirement applies for those styles?
```

## Log files vs added-file invalidation

```sh
# file://./../../../../../gravitle/specifications/cli/commands/batch/README.md
# section Wip file as input
if a file has been added to the wip, even if it's older, we can't garantee the response is still valid

# file://./../../../../../gravitle/specifications/cli/commands/batch/README.md
# section Handling log files
log files are to be ignored for change detection
they are only useful as context for llm prompts

# Reason
Adding a log file to the wip is still adding a file to the wip. The `Wip file as input` rule says that invalidates the response, while `Handling log files` says log files are ignored for change detection. Both rules cannot determine whether commands should run for the same added log file.

# Clarification
Are log files excluded from the `file added to the wip` invalidation rule?
If yes, should that exclusion be explicit?
If no, what exactly does `ignored for change detection` cover?
```

# Status
REVIEW