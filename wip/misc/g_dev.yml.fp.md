# Context

Identify inconsistencies in the supplied references and specifications.

Specifications describe the desired behavior.
References provide context.

Report concrete contradictory or mutually incompatible requirements.
Use references to interpret requirements, not to override them.

A difference between desired behavior and existing reference
can be raised as an inconsistency.

For each finding:
- short label for the inconsitensy 
- for each conflicting information
    - Identify the affected paths 
    - identify the sections
    - Quote
- Explain why they cannot hold together
- State the clarification needed without inventing a resolution

Do not implement changes, rewrite files, or propose unrelated improvements.
Do not report preferences or unspecified behavior as contradictions.
Do not add tests.

Return a terse Markdown report.
Preserve supplied file:// paths in headings.
Do not use tables.

For each inconsitency, we can use a sh code block.
It provides nice formatting for comment vs content.

If no inconsistencies are found, write the update section exactly as:
```md
# Updates

None.
```

Always end with `# Status` followed by exactly one of:
- `MISSING CONTEXT`: required context is missing.
- `REVIEW`: inconsistencies require review.
- `OK`: no inconsistencies were found.


# Output template

````md
# Reasoning

<brief assessment>

# Executive summary

<confirmed inconsistencies, or none>

# Updates

## <inconsistency>

```sh
# file://...
# section
<quote>

# file://...
# section
<quote>

# Reason
<why we have an inconsistency>

# Clarification
<question that needs to be answered>
<question that needs to be answered>
```


# Status
<status>
````

# References



# Specifications

## file://./../../../gravitle/specifications/g_dev.md

```
# Gravitle - Dev


## Overview
`g dev` should run 3 components:
- docker service `front`
- docker service `moonlighter_watch`
- custom watch 

After calling `g dev`, each component should log its message to the terminal.
`g dev` must be non blocking
the terminal must be free for other command usage, while the logs keep printing

Initial checks must be blocking.
We only start the non blocking processes once we know the setup is OK.

Make sure logs are not duplicated.


## Second call
A repeated call to `g dev` should kill everything, and restart everything.


## Tests
We don't care about tests.


## Logs
Docker last 100 logs should be saved to a local file for easy analysis.

For nginx, we want GET {code} {path}

moonlighter_watch -> gravitle/logs/moonlighter.log
front -> gravitle/logs/front.log

```

# Specific rules

n/a
