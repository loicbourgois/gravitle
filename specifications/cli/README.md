# Gravitle CLI


## Tech
The CLI itself should be built using Rust edition 2024.
Helpers can be python and/or shell scripts.
Python code should live in .py files.
Python should be invoqued via uv.


## Commands (non exhaustive list)
- format:   runs cargo fmt
- front:    runs $HOME/github.com/loicbourgois/gravitle/scripts/front.sh
- test:     runs the rust tests, and the python tests
    - all:      default
    - python:   discovers *_test.py in cli/scripts via uv
    - rust:     runs cargo test using cli/Cargo.toml
- up:       runs $HOME/github.com/loicbourgois/gravitle/scripts/up.sh
- dev:      starts development services and CLI watching
- ...


## Installation
The Gravitle development CLI should be made available via the `g` command.


## Auto complete
`g fr<tab>` should autocomplete to `g front`.
`g fo<tab>` should autocomplete to `g format`.
zsh should be supported as the default


## Logs


### Limited
cli.log should contain at most 100 lines
terminal.log should contain at most 100 lines


### Other
All other CLI commands should forward their logs to files in addition to the terminal.
each new run totally replace the file


## Readme
All instructions in the readme should be runnable from anywhere on the machine.
It means using one of these two options:
- CLI, eg `g test`
- full path script, eg `$HOME/github.com/loicbourgois/gravitle/cli/scripts/watch.sh`

Keep the readme barebones. We only want the essential.


## Documentation
commands.yml should contain the list of all g commands, with a short explanation


## Paths
In logs, absolute paths should be formatted starting with a `~`, eg ~/github.com/loicbourgois/gravitle/README.md.


## Tests
Tests should live next to the file they are testing, eg `main.rs` + `main_test.rs`.
Only test the essential.


## Batch vs Status
batch and status are independent commads
output doesn't have to share the same rules
