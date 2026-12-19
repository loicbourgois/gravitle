# Gravitle CLI - Commands


## Commands
- `g code`
- `g flag`


## Logs


### Terminal
Print to terminal


### Disk
save to `~/github.com/loicbourgois/gravitle/logs/commands/<command>.log`
each new run totally replace the file

in the `.log` file, the paths should be written as `~/...` not `/Users/<user>/...`
we want to anonymize the base of the path


### Format
timestamp should be visible in terminal and in file

timestamp are utc `yyyy-mm-dd hh:mm:ss`


### Format Example
```log
[2026-12-12 16:29:37] [start] g code ~/github.com/loicbourgois/gravitle/wip/cli/commands/code/wip.yml
[2026-12-12 16:29:37] [ wip ] writing ~/github.com/loicbourgois/gravitle/wip/cli/commands/code/wip.yml.<command>.md
[2026-12-12 16:29:37] [ wip ] asking <model>
[2026-12-12 16:30:05] [ wip ] ✅ ~/github.com/loicbourgois/gravitle/wip/cli/commands/code/wip.yml.<command>.<model_short>.md
[2026-12-12 16:30:05] [ end ] success
```
