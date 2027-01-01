# Autopilot evaluation

[Comparison image](report.png) · [HTML comparison](report.html)

Physics uses the unchanged Starlight Rust modules. YAML cases configure the ship start, stars, and optional asteroid discs. The ship blueprint is read at runtime.

## Controllers

- Naive: binary heading-error steering.
- PID: proportional, integral, and derivative heading control with binary pulse modulation.
- Advanced: toroidal visibility graph and receding-horizon beam search over binary thrust sequences. Predictions use the unchanged engine, prioritizing star lighting while penalizing collisions, velocity error, and rotation.
- Mistral: single-start nearest-neighbor routing refined with 2-opt, predictive velocity steering, and asteroid avoidance.
- GPT: multi-start nearest-neighbor routing refined with 2-opt, followed by receding-horizon beam search using the unchanged engine. Predictions prioritize target lighting and score estimated travel time, lateral velocity, heading, obstacle clearance, and contacts.
- Gemini: Held–Karp routing for up to 12 stars and nearest-neighbor routing refined with 2-opt for larger cases, followed by toroidal clearance-grid A* navigation, kinematic attitude control, and predictive collision avoidance.

Each pilot independently selects an open star visit order using toroidal center-to-center distance. Naive, PID, and Advanced search for the minimum-distance order exhaustively; Mistral and GPT use heuristic orders refined with 2-opt; Gemini uses Held–Karp through 12 stars and nearest-neighbor plus 2-opt above that. Naive, PID, and Advanced compute obstacle-clearance waypoints; Mistral avoids asteroids around a predicted ship position; GPT evaluates clearance and contacts during prediction; Gemini combines clearance-grid A* waypoints with kinematic steering and predictive avoidance.

## Measurements

- Planned distance ignores inertia and obstacles.
- Traveled distance sums sampled ship-center movement on the unit torus.
- Asteroid contact steps count engine steps with at least one ship-asteroid collision response.
- Fuel counts activated booster-ticks.
- Runtime includes controller planning and trace capture during parallel execution, excluding PNG rendering.

Clearance steering and finite prediction searches do not guarantee collision-free or globally time-optimal motion.

## Images

Each run writes stats YAML and three PNGs:

- `ship_simple`: ship-center path.
- `booster`: separate position and activation traces for both boosters.
- `ship_full`: all ship particles initially and every `ship_period` steps. A period of 5 skips four steps between drawings.

`src/config.yml` configures every color, the drawing period, and trace transparency. Transparency 0 is invisible and 1 is opaque; 0.01 corresponds to alpha = 0.01 × 256.

Default colors:

- Blue: path and full-ship history.
- Gold: stars.
- Gray: asteroids.
- Green X: start.
- Purple hollow particles: ship on each star's first lighting step.
- Red hollow particles: final ship.
- Booster bs: blue when firing, light blue otherwise.
- Booster bd: orange when firing, tan otherwise.

Toroidal boundary crossings are not joined across the image.

`report.png` arranges cases by row and pilots by column. Each panel contains the path visualization and labeled bars for steps, fuel, traveled distance, contact steps, runtime, and lighted stars.

Bars compare pilots within the same test case. Stars use `lighted / total`:
lighting 2 of 5 stars produces a 40% colored bar, regardless of other pilots.
Lower-is-better measurements use `(worst - value) / worst`: values 2, 4,
and 10 produce 80%, 60%, and 0% colored bars, while 1000 and 10000 steps
produce 90% and 0%. If every lower-is-better measurement is zero, bars are
full. Star bars are empty when no stars are lighted or the case contains
no stars; raw counts remain visible.

`report.html` uses the same arrangement, palette, and comparison ratios, and includes all three visualizations and YAML links for every run. Pilot colors reuse the configured ship, star-ship, and end-ship colors.
## Case 01: straight_line — pilot 01 (naive)

- Result: success; stars: 1/1.
- Steps: 272/20000; fuel: 544 booster-ticks.
- Distance: planned 0.500; traveled 0.473.
- Asteroid contact steps: 0.
- Simulation runtime: 25.72 ms.
- Artifacts: [YAML](01/01_stats.yaml), [path](01/01_ship_simple.png), [boosters](01/01_booster.png), [full ship](01/01_ship_full.png).

## Case 02: turning — pilot 01 (naive)

- Result: success; stars: 2/2.
- Steps: 726/20000; fuel: 752 booster-ticks.
- Distance: planned 1.059; traveled 1.639.
- Asteroid contact steps: 0.
- Simulation runtime: 19.00 ms.
- Artifacts: [YAML](02/01_stats.yaml), [path](02/01_ship_simple.png), [boosters](02/01_booster.png), [full ship](02/01_ship_full.png).

## Case 03: wrap_around — pilot 01 (naive)

- Result: success; stars: 2/2.
- Steps: 1503/20000; fuel: 1541 booster-ticks.
- Distance: planned 0.592; traveled 1.310.
- Asteroid contact steps: 0.
- Simulation runtime: 40.95 ms.
- Artifacts: [YAML](03/01_stats.yaml), [path](03/01_ship_simple.png), [boosters](03/01_booster.png), [full ship](03/01_ship_full.png).

## Case 04: path_optimization — pilot 01 (naive)

- Result: success; stars: 4/4.
- Steps: 2539/20000; fuel: 2618 booster-ticks.
- Distance: planned 0.576; traveled 4.176.
- Asteroid contact steps: 0.
- Simulation runtime: 54.75 ms.
- Artifacts: [YAML](04/01_stats.yaml), [path](04/01_ship_simple.png), [boosters](04/01_booster.png), [full ship](04/01_ship_full.png).

## Case 05: collision_avoidance — pilot 01 (naive)

- Result: success; stars: 2/2.
- Steps: 4872/20000; fuel: 5172 booster-ticks.
- Distance: planned 0.506; traveled 4.962.
- Asteroid contact steps: 1673.
- Simulation runtime: 73.21 ms.
- Artifacts: [YAML](05/01_stats.yaml), [path](05/01_ship_simple.png), [boosters](05/01_booster.png), [full ship](05/01_ship_full.png).

## Case 01: straight_line — pilot 02 (pid)

- Result: success; stars: 1/1.
- Steps: 273/20000; fuel: 543 booster-ticks.
- Distance: planned 0.500; traveled 0.472.
- Asteroid contact steps: 0.
- Simulation runtime: 15.02 ms.
- Artifacts: [YAML](01/02_stats.yaml), [path](01/02_ship_simple.png), [boosters](01/02_booster.png), [full ship](01/02_ship_full.png).

## Case 02: turning — pilot 02 (pid)

- Result: success; stars: 2/2.
- Steps: 5521/20000; fuel: 9392 booster-ticks.
- Distance: planned 1.059; traveled 11.906.
- Asteroid contact steps: 0.
- Simulation runtime: 66.01 ms.
- Artifacts: [YAML](02/02_stats.yaml), [path](02/02_ship_simple.png), [boosters](02/02_booster.png), [full ship](02/02_ship_full.png).

## Case 03: wrap_around — pilot 02 (pid)

- Result: success; stars: 2/2.
- Steps: 5970/20000; fuel: 8488 booster-ticks.
- Distance: planned 0.592; traveled 14.108.
- Asteroid contact steps: 0.
- Simulation runtime: 52.44 ms.
- Artifacts: [YAML](03/02_stats.yaml), [path](03/02_ship_simple.png), [boosters](03/02_booster.png), [full ship](03/02_ship_full.png).

## Case 04: path_optimization — pilot 02 (pid)

- Result: success; stars: 4/4.
- Steps: 2475/20000; fuel: 3649 booster-ticks.
- Distance: planned 0.576; traveled 4.472.
- Asteroid contact steps: 0.
- Simulation runtime: 23.46 ms.
- Artifacts: [YAML](04/02_stats.yaml), [path](04/02_ship_simple.png), [boosters](04/02_booster.png), [full ship](04/02_ship_full.png).

## Case 05: collision_avoidance — pilot 02 (pid)

- Result: success; stars: 2/2.
- Steps: 3436/20000; fuel: 4812 booster-ticks.
- Distance: planned 0.506; traveled 5.998.
- Asteroid contact steps: 238.
- Simulation runtime: 73.51 ms.
- Artifacts: [YAML](05/02_stats.yaml), [path](05/02_ship_simple.png), [boosters](05/02_booster.png), [full ship](05/02_ship_full.png).

## Case 01: straight_line — pilot 03 (advanced)

- Result: success; stars: 1/1.
- Steps: 290/20000; fuel: 424 booster-ticks.
- Distance: planned 0.500; traveled 0.458.
- Asteroid contact steps: 0.
- Simulation runtime: 293.40 ms.
- Artifacts: [YAML](01/03_stats.yaml), [path](01/03_ship_simple.png), [boosters](01/03_booster.png), [full ship](01/03_ship_full.png).

## Case 02: turning — pilot 03 (advanced)

- Result: success; stars: 2/2.
- Steps: 815/20000; fuel: 1367 booster-ticks.
- Distance: planned 1.059; traveled 1.329.
- Asteroid contact steps: 0.
- Simulation runtime: 756.69 ms.
- Artifacts: [YAML](02/03_stats.yaml), [path](02/03_ship_simple.png), [boosters](02/03_booster.png), [full ship](02/03_ship_full.png).

## Case 03: wrap_around — pilot 03 (advanced)

- Result: success; stars: 2/2.
- Steps: 1064/20000; fuel: 1480 booster-ticks.
- Distance: planned 0.592; traveled 1.572.
- Asteroid contact steps: 0.
- Simulation runtime: 958.27 ms.
- Artifacts: [YAML](03/03_stats.yaml), [path](03/03_ship_simple.png), [boosters](03/03_booster.png), [full ship](03/03_ship_full.png).

## Case 04: path_optimization — pilot 03 (advanced)

- Result: success; stars: 4/4.
- Steps: 1260/20000; fuel: 1944 booster-ticks.
- Distance: planned 0.576; traveled 1.217.
- Asteroid contact steps: 0.
- Simulation runtime: 1183.12 ms.
- Artifacts: [YAML](04/03_stats.yaml), [path](04/03_ship_simple.png), [boosters](04/03_booster.png), [full ship](04/03_ship_full.png).

## Case 05: collision_avoidance — pilot 03 (advanced)

- Result: success; stars: 2/2.
- Steps: 709/20000; fuel: 1032 booster-ticks.
- Distance: planned 0.506; traveled 0.700.
- Asteroid contact steps: 0.
- Simulation runtime: 730.21 ms.
- Artifacts: [YAML](05/03_stats.yaml), [path](05/03_ship_simple.png), [boosters](05/03_booster.png), [full ship](05/03_ship_full.png).

## Case 01: straight_line — pilot 04 (mistral)

- Result: success; stars: 1/1.
- Steps: 272/20000; fuel: 537 booster-ticks.
- Distance: planned 0.500; traveled 0.472.
- Asteroid contact steps: 0.
- Simulation runtime: 3.71 ms.
- Artifacts: [YAML](01/04_stats.yaml), [path](01/04_ship_simple.png), [boosters](01/04_booster.png), [full ship](01/04_ship_full.png).

## Case 02: turning — pilot 04 (mistral)

- Result: success; stars: 2/2.
- Steps: 2512/20000; fuel: 2601 booster-ticks.
- Distance: planned 1.059; traveled 7.543.
- Asteroid contact steps: 0.
- Simulation runtime: 25.88 ms.
- Artifacts: [YAML](02/04_stats.yaml), [path](02/04_ship_simple.png), [boosters](02/04_booster.png), [full ship](02/04_ship_full.png).

## Case 03: wrap_around — pilot 04 (mistral)

- Result: success; stars: 2/2.
- Steps: 4076/20000; fuel: 4178 booster-ticks.
- Distance: planned 0.592; traveled 12.230.
- Asteroid contact steps: 0.
- Simulation runtime: 59.25 ms.
- Artifacts: [YAML](03/04_stats.yaml), [path](03/04_ship_simple.png), [boosters](03/04_booster.png), [full ship](03/04_ship_full.png).

## Case 04: path_optimization — pilot 04 (mistral)

- Result: step limit; stars: 2/4.
- Steps: 20000/20000; fuel: 20290 booster-ticks.
- Distance: planned 0.576; traveled 13.492.
- Asteroid contact steps: 0.
- Simulation runtime: 167.29 ms.
- Artifacts: [YAML](04/04_stats.yaml), [path](04/04_ship_simple.png), [boosters](04/04_booster.png), [full ship](04/04_ship_full.png).

## Case 05: collision_avoidance — pilot 04 (mistral)

- Result: success; stars: 2/2.
- Steps: 12966/20000; fuel: 13187 booster-ticks.
- Distance: planned 0.506; traveled 13.517.
- Asteroid contact steps: 1389.
- Simulation runtime: 110.31 ms.
- Artifacts: [YAML](05/04_stats.yaml), [path](05/04_ship_simple.png), [boosters](05/04_booster.png), [full ship](05/04_ship_full.png).

## Case 01: straight_line — pilot 05 (gpt)

- Result: success; stars: 1/1.
- Steps: 275/20000; fuel: 508 booster-ticks.
- Distance: planned 0.500; traveled 0.474.
- Asteroid contact steps: 0.
- Simulation runtime: 382.51 ms.
- Artifacts: [YAML](01/05_stats.yaml), [path](01/05_ship_simple.png), [boosters](01/05_booster.png), [full ship](01/05_ship_full.png).

## Case 02: turning — pilot 05 (gpt)

- Result: success; stars: 2/2.
- Steps: 651/20000; fuel: 680 booster-ticks.
- Distance: planned 1.059; traveled 1.651.
- Asteroid contact steps: 0.
- Simulation runtime: 949.59 ms.
- Artifacts: [YAML](02/05_stats.yaml), [path](02/05_ship_simple.png), [boosters](02/05_booster.png), [full ship](02/05_ship_full.png).

## Case 03: wrap_around — pilot 05 (gpt)

- Result: step limit; stars: 0/2.
- Steps: 20000/20000; fuel: 0 booster-ticks.
- Distance: planned 0.592; traveled 0.000.
- Asteroid contact steps: 0.
- Simulation runtime: 21017.02 ms.
- Artifacts: [YAML](03/05_stats.yaml), [path](03/05_ship_simple.png), [boosters](03/05_booster.png), [full ship](03/05_ship_full.png).

## Case 04: path_optimization — pilot 05 (gpt)

- Result: success; stars: 4/4.
- Steps: 2413/20000; fuel: 2163 booster-ticks.
- Distance: planned 0.576; traveled 5.490.
- Asteroid contact steps: 0.
- Simulation runtime: 3313.43 ms.
- Artifacts: [YAML](04/05_stats.yaml), [path](04/05_ship_simple.png), [boosters](04/05_booster.png), [full ship](04/05_ship_full.png).

## Case 05: collision_avoidance — pilot 05 (gpt)

- Result: success; stars: 2/2.
- Steps: 1407/20000; fuel: 1464 booster-ticks.
- Distance: planned 0.506; traveled 1.242.
- Asteroid contact steps: 0.
- Simulation runtime: 1968.39 ms.
- Artifacts: [YAML](05/05_stats.yaml), [path](05/05_ship_simple.png), [boosters](05/05_booster.png), [full ship](05/05_ship_full.png).

## Case 01: straight_line — pilot 06 (gemini)

- Result: success; stars: 1/1.
- Steps: 272/20000; fuel: 544 booster-ticks.
- Distance: planned 0.500; traveled 0.473.
- Asteroid contact steps: 0.
- Simulation runtime: 3.52 ms.
- Artifacts: [YAML](01/06_stats.yaml), [path](01/06_ship_simple.png), [boosters](01/06_booster.png), [full ship](01/06_ship_full.png).

## Case 02: turning — pilot 06 (gemini)

- Result: success; stars: 2/2.
- Steps: 1209/20000; fuel: 1915 booster-ticks.
- Distance: planned 1.059; traveled 2.690.
- Asteroid contact steps: 0.
- Simulation runtime: 13.73 ms.
- Artifacts: [YAML](02/06_stats.yaml), [path](02/06_ship_simple.png), [boosters](02/06_booster.png), [full ship](02/06_ship_full.png).

## Case 03: wrap_around — pilot 06 (gemini)

- Result: success; stars: 2/2.
- Steps: 1664/20000; fuel: 2273 booster-ticks.
- Distance: planned 0.592; traveled 2.965.
- Asteroid contact steps: 0.
- Simulation runtime: 20.64 ms.
- Artifacts: [YAML](03/06_stats.yaml), [path](03/06_ship_simple.png), [boosters](03/06_booster.png), [full ship](03/06_ship_full.png).

## Case 04: path_optimization — pilot 06 (gemini)

- Result: success; stars: 4/4.
- Steps: 1919/20000; fuel: 2485 booster-ticks.
- Distance: planned 0.576; traveled 3.004.
- Asteroid contact steps: 0.
- Simulation runtime: 17.57 ms.
- Artifacts: [YAML](04/06_stats.yaml), [path](04/06_ship_simple.png), [boosters](04/06_booster.png), [full ship](04/06_ship_full.png).

## Case 05: collision_avoidance — pilot 06 (gemini)

- Result: success; stars: 2/2.
- Steps: 967/20000; fuel: 964 booster-ticks.
- Distance: planned 0.506; traveled 0.997.
- Asteroid contact steps: 81.
- Simulation runtime: 6.35 ms.
- Artifacts: [YAML](05/06_stats.yaml), [path](05/06_ship_simple.png), [boosters](05/06_booster.png), [full ship](05/06_ship_full.png).
