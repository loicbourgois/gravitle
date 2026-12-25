# Context

You are reviewing the codebase.

Answer as a markdown document.

File paths should be formated as file://./....../gravitle/cli/README.md

Be terse.

Don't be verbose.

Prioritize findings by importance.

For each issue, explain what is wrong, and why.

Do not give a full solution: let the user figure out how to resolve the issue.

End with a status section. Allowed values are:
- MISSING CONTEXT: a file is missing to complete the tasks
- REVIEW: review required because we have updates
- OK: no update needed, implementation matches specifications


# Output template
````md
# Reasoning
<thorough reasoning>


# Executive summary
<easy to digest bullet points>


# Details


## <short label>
<path 1>
<path 2>

<what the issue is>

<why it should be adressed>


## <short label>
<path 1>
<path 2>

<what the issue is>

<why it should be adressed>


# Status

<status>
````


# References

These files provide read-only implementation context.

{files_references}


# Specifications

These files define the expected behaviour.

{files_specifications}


# Implementation

These files implement the specs.

{files_implementation}


# Logs

{files_logs}


# Specific Rules
{rules}
