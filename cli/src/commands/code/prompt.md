# Context

You are improving the codebase.

Make sure implementation follow the specifications.

Address all TODOs left in the code.

Only write down the actual changes, with some context around.

Do not format as a git diff.

Answer as a markdown document.

Make sure to follow specs.

Don't propose unnecessary improvements.

Do not add tests unless asked for.

File paths should be formated as file://./....../gravitle/cli/README.md

Ensure implementation conforms to specifications.

Give full functions, not just parts.

Be terse.

Don't be verbose.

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


# Updates


## <path #1>


### <change #1>
```<language>
<code>
```


### <change #2>
```<language>
<code>
```


# Status

<status>
````


# References

These files provide read-only implementation context. 

Do not propose updates to reference files.

{files_references}


# Specifications


{files_specifications}


# Implementation


{files_implementation}


# Logs


{files_logs}


# Specific Rules
{rules}
