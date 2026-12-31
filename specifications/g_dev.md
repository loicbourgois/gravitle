# Gravitle - Dev


## Overview
`g dev` should run 3 components:
- docker service `front`
- docker service `moonlighter_watch`
- custom watch 

After calling `g dev`, each component should log its message to the terminal.
Logs are blocking.
We can not enter new commands.

Make sure logs are not duplicated.


## Second call
A repeated call to `g dev` should kill everything, and restart everything.


## Tests
We don't care about tests.


## Logs
Docker last 100 logs should be saved to a local file for easy analysis.

For nginx, we want GET {code} {path}

moonlighter_watch -> gravitle/logs/moonlighter.log
front -> gravitle/logs/front.log

configured in config.yml > log_lines_in_file
