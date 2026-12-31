# Reasoning

The supplied code already separates command execution, prompt rendering, model requests, and logging into focused helpers. Further extraction would add indirection without a clear maintainability benefit. The two model-route parsers intentionally enforce different validation rules and should not be merged casually.

# Executive summary

- No changes proposed; behavior and interfaces remain unchanged.
- No refactoring TODOs appear in the supplied files.
- Reviewed the supplied source only; no code or tests were run.

# Updates

None.

# Status
OK