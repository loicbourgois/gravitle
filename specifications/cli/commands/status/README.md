# Gravitle CLI - status


## Arguments
- `g wip status`: do not show the `ok` tags
- `g wip status --verbose`: show everything


## Goal
Get an overview of where we are at based on the different wip files.


## Flow
- recursively read `~/github.com/loicbourgois/gravitle/wip/**/wip.yml`
- for each wip file
    - validate


## Input logs
files listed under `.logs` should not be taken into account

`[recent] ....` is invalid if the file is listed under `.logs`




## Tags
- ok: nothing to do
- exec: a g command needs to be excuted
    - missing: the response file is missing
    - recent: a file has been updated since the last response
- review: the result of a g command needs to be reviewed
- repair: the wip file has issues
    - missing (file):    a file listed in the wip.yml could not be found
    - invalid (section): a section in the wip.yml is invalid / is missing


## Order
Prioritised actions should be listed down.

In the terminal, we should see, in reverse order of priority:
- ok
- execute a g command
- review response
  review is invalid if the response file is older than an input file
- repair invalid wip


## Output example

`g wip status --verbose`

```log
[timestamp] [  ok  ] ~/github.com/loicbourgois/gravitle/wip/cli/transverse/dev_commands/wip.yml
[timestamp][ exec ] ~/github.com/loicbourgois/gravitle/wip/cli/floop/wip.yml
[timestamp]    g code ~/github.com/loicbourgois/gravitle/wip/cli/floop/wip.yml
[timestamp]        [missing] ~/github.com/loicbourgois/gravitle/wip/cli/floop/wip.yml.cr.gpt-6.1-sol.md
[timestamp][ exec ] ~/github.com/loicbourgois/gravitle/wip/cli/openrouter/wip.yml
[timestamp]    g code ~/github.com/loicbourgois/gravitle/wip/cli/openrouter/wip.yml
[timestamp]        [recent] ~/github.com/loicbourgois/gravitle/cli/src/openrouter/mod.rs
[timestamp]        [  ok  ] ~/github.com/loicbourgois/gravitle/cli/src/logging.rs
[timestamp][review] ~/github.com/loicbourgois/gravitle/wip/cli/wap/wip.yml
[timestamp]    open ~/github.com/loicbourgois/gravitle/wip/cli/wap/wip.yml.cr.gpt-6.1-sol.md
[timestamp][repair] ~/github.com/loicbourgois/gravitle/wip/cli/transverse/refactor/wip.yml
[timestamp]    [missing] ~/github.com/loicbourgois/gravitle/cli/src/commands/code_review/mod.rs
[timestamp]    [invalid] `.implementation` must list at least one file
```


## Status - Parsing
No emoji
valid:   "review"
invalid: "👀review"
