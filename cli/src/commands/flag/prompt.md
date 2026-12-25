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

{files_references}

# Specifications

{files_specifications}

# Specific rules

{rules}
