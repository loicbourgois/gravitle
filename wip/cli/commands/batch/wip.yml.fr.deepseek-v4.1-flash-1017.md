# Reasoning

The supplied `batch` specification contains internal contradictions around `.logs` input handling, reverse ordering, and dry-run verbosity flag notation. The reference `wip.yml` also flags additional specifications not supplied, but the findings below are limited to the supplied specifications.

# Executive summary

Confirmed inconsistencies:
- `.logs` inputs cannot be both ignored and covered by wip-file input tracking.
- The `-r` example treats `flag` as highest priority, while the order list places repair actions above it.
- The `-dvv` example conflicts with the separate `-v` and `-vv` definitions.

# Updates

## logs section input vs wip input

```sh
# file://./../../../../../gravitle/specifications/cli/commands/batch/README.md
# ## Log input files
file from the `.logs` section should be ignored when looking at new input files

# file://./../../../../../gravitle/specifications/cli/commands/batch/README.md
# ## Wip file as input
the wip file should be counted as an input, similar to the sections files
if the wip file is newer, we should run all the commands for that file
if a file has been added to the wip, even if it's older, we can't garantee the response is still valid

# Reason
The `.logs` section is part of the wip file. Counting the wip file as an input means any change to `.logs` makes the wip file newer and triggers all commands, so `.logs` changes are not ignored. Likewise, adding a file under `.logs` is "a file has been added to the wip", which the second quote says must trigger revalidation, contradicting the ignore rule.

# Clarification
Should changes to the `.logs` section be excluded from the wip file's input timestamp/content comparison?
Are files added under `.logs` exempt from the "file has been added to the wip" rule?
```

## reverse priority example vs order list

```sh
# file://./../../../../../gravitle/specifications/cli/commands/batch/README.md
# ## Arguments
`g batch -r`: reverse output
  shows highest prio down
  eg, `flag` will be down in the termnial

# file://./../../../../../gravitle/specifications/cli/commands/batch/README.md
# ## Order
- repair invalid section
- repair missing file
- review/missing flag
- exec flag
- review/missing code
- exec code
- review/missing refactor
- exec refactor

# Reason
The order list places `repair invalid section` and `repair missing file` above the `flag` command. If `-r` puts the highest priority at the bottom, the bottom item should be the highest-priority repair action, not `flag`. The example cannot hold with the order list unless repair actions are excluded from reversal, which is not stated.

# Clarification
Are repair actions subject to `-r` reversal?
If yes, which specific item is highest priority? If no, how are they rendered?
```

## dry-run verbosity flag combination

```sh
# file://./../../../../../gravitle/specifications/cli/commands/batch/README.md
# ## Arguments
`g batch -v`: show more info
`g batch -vv`: show all info

# file://./../../../../../gravitle/specifications/cli/commands/batch/README.md
# ## Arguments
we can combine `-d` and `-v`: `g batch -dvv`: show all tags in dry run mode

# Reason
The specification defines `-v` as one verbosity level and `-vv` as two. Combining `-d` and `-v` should be `-dv`, not `-dvv`. The example `-dvv` combines `-d` with `-vv`, not `-v`. This is an internal inconsistency in the flag notation.

# Clarification
Is `-dvv` intended to mean `-d` plus `-vv` (verbosity 2), or is the prose "combine `-d` and `-v`" incorrect?
What is the correct flag for verbosity 1 with dry-run?
```

# Status
REVIEW