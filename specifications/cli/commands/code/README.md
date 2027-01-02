# Gravitle CLI - code


`g code <path>`


## Arguments
- path: path to a wip.yml file


### Status - markdown parsing
The status must be parsed using the last non empty line.

If the status can not be parsed, we have an error status.

We should parse against `lower(strip(remove_spaces(last_non_empty_line(response))))`

- MISSING CONTEXT: a file is missing to complete the tasks
- REVIEW: review required because we have updates
- OK: no update needed, implementation matches specifications


### Status - terminal output
- ❌: error: an error happened
- ⚠️: missing context: a file is missing to complete the tasks
- 👀: review: review required because we have updates
- ✅: ok: no update needed, implementation matches specifications


## Input
- references: context to help with the implementation. these can not be updated directly
- specifications: the desired output
- implementation: the actual code implementing the feature
- logs: the observed output, helpful to validate behaviour
- rules: specific rules for this task


## Output
- wip.yml.cp.md: code prompt
- wip.yml.cr.<model_short>.md: code response


## Prompt
we should use `code/prompt.md` as the prompt template


## Optimization
requests should run in parrallel


## handling md response
if the response starts and ends with backticks, 
we should parse the inner part, to properly extract the status
