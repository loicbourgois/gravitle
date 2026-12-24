# Gravitle CLI - flag


`g flag <path>`


## Arguments
- path: path to a wip.yml file


## Input
- references: context to help with the implementation
- specifications: the desired output
- rules: specific rules for this task


## Output
- wip.yml.fp.md:               flag prompt
- wip.yml.fr.<model_short>.md: flag response


## Goal
Flag inconsistencis in between specifications, and references.


## Review
if status = review: eyes emoji


## Optimization
calls should run in parallel