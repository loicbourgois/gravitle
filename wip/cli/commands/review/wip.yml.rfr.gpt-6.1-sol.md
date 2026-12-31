# Reasoning
Shared helpers already centralize prompt rendering, response generation, HTTP requests, and logging. Further extraction offers no clear maintainability benefit. The route parsers enforce different validation rules and should remain separate.

# Executive summary
- No justified cleanup identified; behavior and interfaces remain unchanged.
- No refactoring TODOs appear in the supplied files.
- Reviewed source only; no code or tests were run.

# Updates
None.

# Status
OK