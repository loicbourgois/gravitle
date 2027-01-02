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

naming: output/{test_id}/{autopilot_id}_{kind}.{extension}
eg: output/01/01_booster.png
eg: output/01/01_ship_simple.png
eg: output/01/01_ship_full.png

We want all colors to be configurable

we should aim for a darkmode first config

final log should print the full path as `~/...`

for bar graphs, we should show the good portion in color, and bad as empty
that way, more is always better
- stars: 2/5 == 40% colored / 60% empty
- steps: 1000 vs 10000 == 10% empty, 90% colored / 100% empty

for bar graphs, we want ratio comparison
best is not always 100%
eg, 
  2 vs 4 vs 10, with lowere == better
  -> 2 = 80% , 4 = 60% , 10 = 0%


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
