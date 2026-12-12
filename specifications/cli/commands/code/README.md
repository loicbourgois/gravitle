# Gravitle CLI - code


`g code <path>`


## Arguments
- path: path to a wip.yml file


## Logs


### Terminal
Print to terminal


### Disk
save to `~/github.com/loicbourgois/gravitle/logs/commands/code.log`
each new run totally replace the file

in the `.log` file, the paths should be written as `~/...` not `/Users/<user>/...`
we want to anonymize the base of the path

timestamp should be visible in terminal and in file

timestamp are utc `yyyy-mm-dd hh:mm:ss`


```log
[2026-12-12 16:29:37] [start] g code ~/github.com/loicbourgois/gravitle/wip/cli/commands/code/wip.yml
[2026-12-12 16:29:37] [ wip ] writing ~/github.com/loicbourgois/gravitle/wip/cli/commands/code/wip.yml.cp.md
[2026-12-12 16:29:37] [ wip ] asking openrouter/openai/openai/gpt-6.1-sol/high
[2026-12-12 16:30:05] [ wip ] ✅ ~/github.com/loicbourgois/gravitle/wip/cli/commands/code/wip.yml.cr.gpt-6.1-sol.md
[2026-12-12 16:30:05] [ end ] success
```


### Status
Depending on status, 

The status must be parsed using the last non empty line.

If the status can not be parsed, we have an error status.

We should parse against `lower(strip(remove_spaces(last_non_empty_line(response))))`

- ❌ ERROR: a file is missing to complete the tasks
- ⚠️ MISSING CONTEXT: a file is missing to complete the tasks
- 👀 REVIEW: review required because we have updates
- ✅ OK: no update needed, implementation matches specifications


## Model
We want to be able to route requests via different provider / proxy, etc.
When using openrouter, we want to clearly define the exact provider to use.

- openrouter/mistralai/z-ai/glm-5.4/high
    - router: openrouter
    - provider: mistralai
    - model: z-ai/glm-5.4
    - reasoning: high
- openrouter/openai/openai/gpt-6.1-sol/high
    - router: openrouter
    - provider: openai
    - model: openai/gpt-6.1-sol
    - reasoning: high
- openai/gpt-6.1-sol/high
    - provider: openai
    - model: gpt-6.1-sol
    - reasoning: high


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
