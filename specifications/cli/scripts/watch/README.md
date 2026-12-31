# Gravitle - watch


## Startup
All triggerable flow should be run once at watch startup


## Trigger CLI lint
run `~/github.com/loicbourgois/gravitle/cli/scripts/lint.sh` on change to:
- ~/github.com/loicbourgois/gravitle/cli/src/*
- ~/github.com/loicbourgois/gravitle/cli/Cargo.toml
- ~/github.com/loicbourgois/gravitle/cli/scripts/lint.sh


## Trigger CLI format 
run `~/github.com/loicbourgois/gravitle/cli/scripts/format.sh` on change to:
- ~/github.com/loicbourgois/gravitle/cli/src/*
- ~/github.com/loicbourgois/gravitle/cli/Cargo.toml
- ~/github.com/loicbourgois/gravitle/cli/scripts/format.sh


## Auto rebuild
Change to gravitle/cli non generated files should trigger a rebuild.
A succesfull rebuild should trigger an install, including auto complete.
The watch should be started via $HOME/github.com/loicbourgois/gravitle/cli/scripts/watch.sh
We should have an easy way to check wether or not watch is active.
Generated files must not trigger rebuilds.
examples:
- Git internals and Python bytecode caches
- cli/target and cli/logs
- Todo prompts: *.t.p.md
- Todo responses: *.t.r.<short model name>.md
