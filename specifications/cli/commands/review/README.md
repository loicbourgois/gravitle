# Gravitle CLI - review


`g review <path>`


## Arguments
- path: path to a wip.yml file


## Output
- wip.yml.rp.md:               review prompt
- wip.yml.rr.<model_short>.md: review response


## Logs


### Terminal
Print to terminal


### Disk
save to `~/github.com/loicbourgois/gravitle/logs/commands/<command>.log`
each new run totally replace the file

in the `.log` file, the paths should be written as `~/...` not `/Users/<user>/...`
we want to anonymize the base of the path

timestamp should be visible in terminal and in file

timestamp are utc `yyyy-mm-dd hh:mm:ss`


### Status
Depending on status, 

The status must be parsed using the last non empty line.

If the status can not be parsed, we have an error status.

We should parse against `lower(strip(remove_spaces(last_non_empty_line(response))))`

- MISSING CONTEXT: a file is missing to complete the tasks
- REVIEW: review required because we have updates
- OK: no update needed, implementation matches specifications


## Input
- references: context to help with the implementation
- specifications: the desired output
- implementation: the actual code implementing the feature
- logs: the observed output, helpful to validate behaviour
- rules: specific rules for this task


## handling md response
if the response starts and ends with backticks, 
we should parse the inner part, to properly extract the status
