# Reasoning

Compared all supplied specifications against each other, focusing on command identity, command enumerations, logging, statuses, and cross-file requirements. Most log/timestamp/status rules are mutually consistent (e.g. `g batch` timestamp exception is restated consistently in both `batch/README.md` and `commands/README.md`; nginx log format in `g_dev.md` matches `nginx.md` intent). Two documentation-identity/enumeration conflicts remain. Note: `cli/openrouter/README.md` is supplied twice with identical content — a duplication in the reference set, not a contradiction.

# Executive summary

- The command index `commands/README.md` enumerates only `g code`, `g flag`, `g refactor`, `g batch`, while other command specifications (`g dev`, `g review`, `g code review`, `g wip status`, ...) exist; unlike `cli/README.md`, the list carries no "non exhaustive" qualifier.
- Two distinct command specifications (`review` and `code_review`) share the identical title "Gravitle CLI - review" while defining different commands and output files.

# Updates

## Command index list conflicts with other specified commands

```sh
# file://./../../../../../gravitle/specifications/cli/commands/README.md
# Commands
"- `g code`
- `g flag`
- `g refactor`
- `g batch`"

# file://./../../../../../gravitle/specifications/cli/README.md
# Commands (non exhaustive list)
"- dev:       starts development services and CLI watching"

# file://./../../../../../gravitle/specifications/cli/commands/review/README.md
# header / Arguments
"# Gravitle CLI - review

`g review <path>`"

# file://./../../../../../gravitle/specifications/cli/commands/status/README.md
# Arguments
"- `g wip status`: do not show the `ok` tags"
```

# Reason
`commands/README.md` presents a "Commands" list with no exhaustiveness qualifier, implying these four are the g commands. However `g dev` and `g review` (and `g wip status`) are defined as commands in sibling specifications. `cli/README.md` explicitly marks its own command list "non exhaustive"; `commands/README.md` does not, so the two enumerations cannot both be read as consistent descriptions of the command set.

# Clarification
- Is `commands/README.md` intended as an exhaustive list of all g commands, or should it be marked non-exhaustive like `cli/README.md`?
- Should `g dev`, `g review`, `g code review`, and `g wip status` be added to the `commands/README.md` list?

## Two commands share the title "Gravitle CLI - review"

```sh
# file://./../../../../../gravitle/specifications/cli/commands/review/README.md
# header / Arguments / Output
"# Gravitle CLI - review

`g review <path>`
...
- wip.yml.rp.md:               review prompt"

# file://./../../../../../gravitle/specifications/cli/commands/code_review/README.md
# header / Arguments / Output
"# Gravitle CLI - review

`g code review <path>`
...
- wip.yml.crp.md:               code review prompt"
```

# Reason
Both specifications claim the identity "Gravitle CLI - review", yet they define different invocations (`g review` vs `g code review`) and different output files (`wip.yml.rp.md` vs `wip.yml.crp.md`). A reader or implementer resolving "the review command" from the title alone gets two incompatible commands. Additionally, the `batch` specification refers to "review/missing flag" without disambiguating which review command is meant.

# Clarification
- Which command is canonically "review": `g review` or `g code review`?
- Should the `code_review` specification title be renamed (e.g. "Gravitle CLI - code review") to remove the collision?
- In `batch`'s ordering ("review/missing flag"), which review command does "review" refer to?

# Status
REVIEW