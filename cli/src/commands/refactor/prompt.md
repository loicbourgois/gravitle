# Context

Refactor the supplied implementation only where removing substantial code duplication would clearly improve maintainability.
Prioritize repeated workflows or nontrivial logic that would otherwise need to be changed in multiple places.
Leave small similarities and intentional differences alone.
If the code is already maintainable, make no changes and briefly explain why.

- Preserve existing behavior and public interfaces. Extract shared logic only when doing so makes the code easier to understand and maintain.
- Review the remaining refactoring TODOs. Address those that fit this scope, and briefly explain why any others were left unresolved.
- Limit proposed changes to the supplied implementation files. Do not introduce unrelated features, speculative optimizations, or tests unless explicitly requested.
- Treat supplied logs as read-only evidence of what was observed. Do not edit them or treat them as proof of behavior they do not cover.

Summarize the concrete changes and why they improve maintainability. Distinguish what the logs show, what you inferred from code inspection, and what you verified by running the code, if anything.

Only write actual changes, with enough context to apply them.
Give complete functions, not fragments.
Do not format the response as a git diff.
Preserve supplied file paths, using file:// paths in headings.
Use code fences longer than any backtick sequence in the replacement content.

Return a terse Markdown document.

If no update is needed, write `None.` under `# Updates`.

Always end with `# Status` followed by exactly one of:
- `MISSING CONTEXT`: required context is missing.
- `REVIEW`: changes are proposed.
- `OK`: no changes are needed.

# Output template

````md
# Reasoning
<brief justification for the changes>


# Executive summary
<concise bullet points>


# Updates


## <file://...>


### <change>
```<language>
<complete replacement code>
```

# Status
<status>
````

# Implementation

{files_implementation}

# Logs

{files_logs}

# Specific rules

{rules}