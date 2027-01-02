# Gravitle CLI - batch



## Arguments
- `g batch`: run normally
- `g batch --dry-run`: print the status and command that would run
  `g batch -d`: alias
  replaces the `⢹` spinner with a 🔄 emoji
- `g batch -v`: show more info
- `g batch -vv`: show all info
- `g batch -r`: reverse output
  shows highest prio down
  eg, `flag` will be down in the termnial
- `g batch -a`: bypass `batch_max` and process/show all commands

we can combine `-d` and `-v`: `g batch -dvv`: show all tags in dry run mode


## Dry run verbosity
0: ❌ + 🛠️ + ⚠️ + 👀 + ☑️ + 🔄 + ❔
1: ❌ + 🛠️ + ⚠️ + 👀 + ☑️ + 🔄 + ❔ + 🆕
2: ❌ + 🛠️ + ⚠️ + 👀 + ☑️ + 🔄 + ❔ + 🆕 + ✔️ + ✅ 


## Goal
Run up to `batch_max` commands

`batch_max` is configured in ~/github.com/loicbourgois/gravitle/cli/src/config.yml


## Config
~/github.com/loicbourgois/gravitle/cli/src/config.yml is loaded at run time
not compile time


## Supported g commands
- flag
- code
- refactor


## Order
- repair invalid section
- repair missing file
- review/missing flag
- exec flag
- review/missing code
- exec code
- review/missing refactor
- exec refactor


for each wip
    for each command
        if any input file is newer than the response file (or if there is no response yet)
            we run `exec`
        else
            `review` blocks `exec`


Secondary ordering is done my taking the average age of the input files. More recent has higher priority.


## Output


### -dv
```sh
🛠️ open {wip file}
🔄 g code ...
    ☑️ {response}
    🔄 {response}
👀 g code ...
    👀 open {response}
...
```


### wip
command in progress show an interactive spinner: "⢹", "⣸", "⣴", "⣦", "⣇", "⡏", "⠟", "⠻"

```sh
🛠️ open {wip file}
⢹ g code ...
    ⢹ {response}
    ☑️ {response}
👀 g code ...
    👀 open {response}
...
```


### done
```sh
👀 g code ...
    👀 <response>
    ☑️ <response>
👀 g code ...
    👀 <response>
    👀 <response>
...
```


## end line
during the process we should show a blank line after the last `    ⢹ ...`

at the end of the process, we should see the terminal prompt just after the last line 

this will avoid a jump when the command is finished, and the next terminal prompt is shown

````
⢹ g refactor ...
    ⢹ ...
[cursor]<empty>
````

````
✅ g refactor...
    ☑️ ...
~/gh/s/cli/wip %
````


## status
braille spinner: wip
❌: error
🛠️: need repair
⚠️: missing context
👀: need review
🔄: command needs execution
🆕: input file is more recent
🔄: response need refresh
    used if an input is new
✔️: file is not newest
☑️: model response is ok
✅: command is ok: no need for exec
❔: response file is missing

`🔄` is only valid in dry-run mode
`🔄` has 2 meanings on purpose

if a command is actively running, we must use the braille spinner


## Timestamp


### Terminal
`g batch` owns output should not print datetime to the terminal

it's an interactive command


### File
`g batch` logs file copy should include datetime


## Ignore
commands can be ignored
if a command is ignored, the associated rules are not checked

example:
    config: `ignore.code: true`
    behaviour: no message "`.implementation` must list at least one file"


## Invalid states
⏸️ pause is not a valid state


## Terminal
in the terminal, for batch interactive (no dry run) we should stay on the same section of the terminal

the top up `batch_max` actions should show updates in place 


## render
in live mode, we should refresh all (limited by batch_max) actions status on each render loop, even the completed ones
we want the full view updated
for 10 actions, we should see around 20 lines udpated
```
👀 g code ~/github.com/loicbourgois/gravitle/wip/misc/nginx.yml
    👀 ~/github.com/loicbourgois/gravitle/wip/misc/nginx.yml.cr.gpt-6.1-sol.md
...
```


## Wip file handling
if the wip file is newer, we should evaluate which commands to run (if the responses are outdated)
if a file has been added to the wip, even if it's older, we can't garantee the response is still valid
only use timestamps. do not add snapshots


## Enabled commands
all commands are enabled by default
only the `ignore` key control which commands to skip
it's not because sections are missing that a command should be skipped
if sections are missing without the proper ignore, we need to repair


## Handling log files
log files are to be ignored for change detection (except for the path itself, when listed in a wip file)
they are only useful as context for llm prompts
a newer log file listed under `.logs` does not trigger `exec`

however, if it means the wip file is now more recent than a response, 
we should assess back if the response should be fetched or not
depending on the other inputs for the command


## Optimization
All actions (up to batch_max) must run in parrallel.


## handling md response
if the response starts and ends with backticks, 
we should parse the inner part, to properly extract the status
