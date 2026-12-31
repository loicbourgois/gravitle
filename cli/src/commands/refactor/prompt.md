# Context

Clean up the supplied implementation to improve readability and maintainability.
Make only justified, behavior-preserving changes.
If no cleanup is needed, make no changes and briefly explain why.

- Preserve existing behavior and public interfaces. Extract shared logic only when doing so makes the code easier to understand and maintain.
- Review the remaining refactoring TODOs. Address those that fit this scope, and briefly explain why any others were left unresolved.
- Limit proposed changes to the supplied implementation files. Do not introduce unrelated features, speculative optimizations, or tests unless explicitly requested.

Summarize the concrete changes and why they improve maintainability. State what, if anything, you verified by running the code.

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


## file://...


### <change>
```<language>
<complete replacement code>
```

# Status
<status>
````

# Implementation

{files_implementation}

# Specific rules

{rules}