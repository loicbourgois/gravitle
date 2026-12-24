# Reasoning

Cross-checked the batch specification, the commands README, the CLI README, and the reference wip file for mutually incompatible requirements. Emoji sets, timestamp rules, log paths, ignore semantics, ordering, and verbosity levels are mutually consistent (the `g batch` timestamp exception is explicitly stated in the commands README). One concrete incompatibility was found in the autocomplete requirements: the claimed unique completion for `g fr<tab>` cannot hold given the command set defined in the commands README.

# Executive summary

- Autocomplete contradiction: `g fr<tab>` is required to complete uniquely to `g front`, but `g refactor` is also a `g` command and shares the `fr` prefix, so completion cannot resolve uniquely to `front`.

# Updates

## Autocomplete: `g fr<tab>` is ambiguous with `g refactor`

```sh
# file://./../../../../../gravitle/specifications/cli/README.md
# Auto complete
"`g fr<tab>` should autocomplete to `g front`."

# file://./../../../../../gravitle/specifications/cli/commands/README.md
# Commands
"- `g code`
- `g flag`
- `g refactor`
- `g batch`"

# Reason
`g refactor` and `g front` both start with the prefix `fr`. With zsh completion over the full set of `g` commands, `g fr<tab>` matches two commands and cannot autocomplete uniquely to `g front` as required. (By contrast, `g fo<tab>` → `g format` is unambiguous, since no other `g` command starts with `fo`.)

# Clarification
Should `g fr<tab>` complete to `g front` (and if so, how must the collision with `g refactor` be resolved), or should the autocomplete requirement be relaxed to listing both matches?
Should the autocomplete behavior be specified per-prefix against the full command list in commands.yml?
```

# Status
REVIEW