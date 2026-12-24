# Reasoning

The supplied generator’s output filenames differ from those required by the review specification.

# Executive summary

- One mismatch affects both prompt and response filenames.

# Updates

## Review artifact filenames

### file://./../../../../../gravitle/specifications/cli/commands/code_review/README.md

```sh
# Section: Output
- wip.yml.crp.md:               code review prompt
- wip.yml.crr.<model_short>.md: code review response
```

### file://./../../../../../gravitle/cli/src/commands/code/mod.rs

```sh
# Section: generate
let prompt_path = appended_path(path, ".cp.md");

# Section: generate_response
let response_path = appended_path(path, &format!(".cr.{}.md", model.short_name()));

# Reason
For wip.yml, the supplied generator writes wip.yml.cp.md and
wip.yml.cr.<model_short>.md, not the specified review artifacts.
These filename contracts cannot both describe the same generation flow.

# Clarification
Is this generator intended to serve g code review, or does it belong
exclusively to a separate g code operation?
```

# Status
REVIEW