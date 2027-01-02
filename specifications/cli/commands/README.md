# Gravitle CLI - Commands


## Commands
- `g code`
- `g flag`
- `g refactor`
- `g batch`


## Logs


### Terminal
Print to terminal


### Disk
save to `~/github.com/loicbourgois/gravitle/logs/commands/<command>.log`
each new run totally replace the file

in the `.log` file, absolute paths should be formatted starting with a `~`
we want to anonymize the base of the path


### Format
timestamp should be visible in terminal and in file

timestamp are utc `yyyy-mm-dd hh:mm:ss`

timestamp are not shown in terminal for `g batch`


### Format Example
```log
[2026-12-12 16:29:37] [start] g code <file>
[2026-12-12 16:29:37] [ wip ] ...
[2026-12-12 16:29:37] [ wip ] ...
[2026-12-12 16:30:05] [ wip ] ...
[2026-12-12 16:30:05] [ end ] success
```
