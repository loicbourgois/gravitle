# Gravitle - Autopilot


## Goal
Implement and compare different autopilot logic


## Physics engine
Based on starlight rust engine


## Evaluate
`$HOME/github.com/loicbourgois/gravitle/autopilot/evaluate.sh`


## Tech
rust only


## Output
4 files per autopilot x test case
- yaml file with stats
- png tracing the path of the ship
- png tracing booster activation
  we want 1 trace per booster, with a different color depending on firing or not
- png tracing full ship
  we trace the full ship each `period` time: 5 -> 4 off 1 on
  this will give a kind of flowing effect
  let's use a configurable transparency: 0.01 -> alpha = 0.01 * 256

1 final md report
no table, prefer lists

1 final png image with graphs and viz
we can make the image as big as needed: we'll zoom in/out as needed

1 final html file, with images
same principles as the png
- one row per config
- each pilot on a column

1 final yml report: high level stats only

1 final tsv report: high level stats only

naming: output/{test_id}/{autopilot_id}_{kind}.{extension}
eg: output/01/01_booster.png
eg: output/01/01_ship_simple.png
eg: output/01/01_ship_full.png

We want all colors to be configurable

we should aim for a darkmode first config

final log should print the full path as `~/...`

for bar graphs, we should distinguish between higher is better and lower is better
- higher is better: green bar
- lower is better: red bar

we want proportianal size between pilots
for a given test_case, we want to compare all pilots easily


### report.md
Should list down percentage of steps that have been aborted due to the ms_per_step limit


## End condition
each test stops after N steps or after all stars are lighted

even if no booster has ever been started, we stop after N steps

we want to encourage each pilot to start boosters ASAP

we assume all test case require firing bossters to reach stars


## Constraints
Must use the exact code from starlight
ok to build adapters if needed

must run evaluations in parallel


## Ship
read gravitle/blueprint/ship.txt directly, and build the particles&links at runtime


## Test cases
test cases should be configured in yaml files

unless explitely stated otherwise in the specs, ship should start at (0.5 ; 0.25)
this should be configured in the yaml level definition
not as a default in code


## Linter
we need a script to run clippy, and store to a lint.log file
full reset of lint.log each time
enable all rule by default
some rules can be disabled manually


## Autopilots independence
Pure math functions can be shared 

secret sauce must be isolated to a single autopilot implementation

- shortest_straight_line_distance: can be shared, there is only one good way to do it
- shortest_path_around_obstacle: can not be shared. there can be multiple implementation


## Drawings
Start position should be symbolized by a X cross.

End position should show the full ship (all particles of it).
each end ship particle should be an empty circle (we want to see the other objects if colliding).

We should also see a full ship drawing on each starlight, 
meaning each time a ship first collides with each star.


## Autopilots
- pilot_01_naive: shared
- pilot_02_pid: shared
- pilot_03_advanced: shared
- pilot_04_mistral: mistral only
- pilot_05_gpt: gpt only
- pilot_06_gemini: gemini only

make sure models in charge of custom engines have access to the same information 
we want a fair comparison


## Constraints


### Startup
No preplanning is allowed before startup

Compute is only done on each step

We allow multi step compute, for long term tasks

This must fit in the N ms allowed for each step


### Step
Each pilot has max N ms for each step

This is enforced by the evaluator, not by each pilot

If the pilot does not return before the N ms, we abort for this step, and continue to the next step

pilot are independent


## Progress
`evaluate` should show progress

we want to know where we are at in terms of test_case / pilots done.


## Config
we want to configure which cases and pilots are to be run


## Test case management
adding a new test case should be easy
- add test_case/xx.yml
- update config.yml
- run evaluate
