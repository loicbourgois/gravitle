# Reasoning
The implementation already separates command orchestration, prompt rendering, API requests, and logging into focused helpers. Further extraction would mostly add indirection. The route parsers have different validation and error behavior, so merging them would not be a straightforward cleanup.

# Executive summary
- No changes proposed.
- No refactoring TODOs found in the supplied files.
- Static review only; no code or tests run.

# Updates
None.

# Status
OK