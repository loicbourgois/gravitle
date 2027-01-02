# Autopilot evaluation

[Comparison image](report.png) · [HTML comparison](report.html) · [YML summary](report.yml) · [TSV summary](report.tsv)

The YML and TSV summaries contain one high-level record per case/pilot, including success, steps, aborted-step percentage, stars, fuel, distance, contacts, and runtime. Detailed targets and final positions remain in per-run YAML.

## Controllers

- Naive: binary heading-error steering.
- PID: proportional, integral, and derivative heading control with binary pulse modulation.
- Advanced: exhaustive toroidal open-tour routing, cached visibility-graph waypoints, intercept guidance, stopping-angle attitude control, and kinematic rollouts for asteroid avoidance. Evaluation uses the unchanged Starlight engine; this pilot’s predictions approximate rigid-body motion.
- Mistral: Held–Karp routing for up to 13 stars; nearest-neighbor initialization refined with seeded simulated annealing and 2-opt for larger cases; predictive velocity steering and asteroid avoidance.
- GPT: multi-start nearest-neighbor routing refined with 2-opt, followed by four-step rollouts of all four booster combinations using the unchanged Starlight engine. Predictions prioritize target lighting and score estimated travel time, lateral velocity, heading, obstacle clearance, and contacts.
- Gemini: Held–Karp routing for up to 12 stars and nearest-neighbor routing refined with 2-opt for larger cases, followed by toroidal clearance-grid A* navigation, kinematic attitude control, and predictive collision avoidance.

Routing runs inside the first timed simulation step, never before startup.

Workers acknowledge readiness before the step response budget begins. This handshake performs no blueprint loading, controller construction, or planning. The evaluator then enforces `ms_per_step` as a wall-clock response budget covering request preparation, worker communication, blueprint loading, controller construction, planning, and command computation. On timeout, it kills and reaps the worker, disables both boosters for that step, and continues simulation. Before the next timed request, it starts a fresh worker while retaining any previously accepted route. Late commands are never applied.

## Measurements

- Planned distance ignores inertia and obstacles. If no timed step returns a plan, planned distance is zero and targets are empty.
- Traveled distance sums sampled ship-center movement on the unit torus.
- Asteroid contact steps count engine steps with at least one ship-asteroid collision response.
- Fuel counts activated booster-ticks.
- Runtime includes evaluation setup, controller planning, worker startup and communication, timeout handling, simulation, and trace capture during parallel execution. It excludes PNG rendering.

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

Bar colors identify metric direction: higher-is-better metrics use `colors.higher_is_better` (green by default), and lower-is-better metrics use `colors.lower_is_better` (red by default).

Bars compare pilots within the same test case. Stars use `lighted / total`:
lighting 2 of 5 stars produces a 40% colored bar, regardless of other pilots.
Lower-is-better measurements use `value / maximum`: values 2, 4,
and 10 produce 20%, 40%, and 100% colored bars, while 1000 and 10000 steps
produce 10% and 100%. Runtime uses the same proportional scale.
Shorter lower-is-better bars are better; fuller star bars are better.
If every measurement for a metric is zero, its bars are empty.
Star bars are empty when the case contains no stars; raw counts remain visible.

`report.html` uses the same arrangement, metric colors, and comparison ratios, and includes all three visualizations and YAML links for every run. Pilot-identifying text retains the configured ship, star-ship, and end-ship palette.

## Case 01: straight_line — pilot 01 (naive)

- Result: success; stars: 1/1.
- Steps: 275/4000; fuel: 536 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 7/275 (2.55%).
- Distance: planned 0.500; traveled 0.473.
- Asteroid contact steps: 0.
- Simulation runtime: 241.88 ms.
- Artifacts: [YAML](01/01_stats.yaml), [path](01/01_ship_simple.png), [boosters](01/01_booster.png), [full ship](01/01_ship_full.png).

## Case 02: turning — pilot 01 (naive)

- Result: success; stars: 2/2.
- Steps: 2670/4000; fuel: 2651 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 131/2670 (4.91%).
- Distance: planned 1.059; traveled 8.792.
- Asteroid contact steps: 0.
- Simulation runtime: 2086.56 ms.
- Artifacts: [YAML](02/01_stats.yaml), [path](02/01_ship_simple.png), [boosters](02/01_booster.png), [full ship](02/01_ship_full.png).

## Case 03: wrap_around — pilot 01 (naive)

- Result: success; stars: 2/2.
- Steps: 1209/4000; fuel: 1126 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 114/1209 (9.43%).
- Distance: planned 0.592; traveled 2.039.
- Asteroid contact steps: 0.
- Simulation runtime: 1498.23 ms.
- Artifacts: [YAML](03/01_stats.yaml), [path](03/01_ship_simple.png), [boosters](03/01_booster.png), [full ship](03/01_ship_full.png).

## Case 04: path_optimization — pilot 01 (naive)

- Result: step limit; stars: 3/4.
- Steps: 4000/4000; fuel: 3970 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 138/4000 (3.45%).
- Distance: planned 0.576; traveled 5.271.
- Asteroid contact steps: 0.
- Simulation runtime: 2365.88 ms.
- Artifacts: [YAML](04/01_stats.yaml), [path](04/01_ship_simple.png), [boosters](04/01_booster.png), [full ship](04/01_ship_full.png).

## Case 05: collision_avoidance — pilot 01 (naive)

- Result: success; stars: 2/2.
- Steps: 1716/4000; fuel: 1637 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 124/1716 (7.23%).
- Distance: planned 0.506; traveled 1.468.
- Asteroid contact steps: 314.
- Simulation runtime: 1814.61 ms.
- Artifacts: [YAML](05/01_stats.yaml), [path](05/01_ship_simple.png), [boosters](05/01_booster.png), [full ship](05/01_ship_full.png).

## Case 06: multi — pilot 01 (naive)

- Result: step limit; stars: 1/3.
- Steps: 4000/4000; fuel: 4086 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 131/4000 (3.27%).
- Distance: planned 1.061; traveled 5.684.
- Asteroid contact steps: 313.
- Simulation runtime: 2406.16 ms.
- Artifacts: [YAML](06/01_stats.yaml), [path](06/01_ship_simple.png), [boosters](06/01_booster.png), [full ship](06/01_ship_full.png).

## Case 01: straight_line — pilot 02 (pid)

- Result: success; stars: 1/1.
- Steps: 278/4000; fuel: 531 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 8/278 (2.88%).
- Distance: planned 0.500; traveled 0.474.
- Asteroid contact steps: 0.
- Simulation runtime: 241.70 ms.
- Artifacts: [YAML](01/02_stats.yaml), [path](01/02_ship_simple.png), [boosters](01/02_booster.png), [full ship](01/02_ship_full.png).

## Case 02: turning — pilot 02 (pid)

- Result: success; stars: 2/2.
- Steps: 1841/4000; fuel: 2560 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 128/1841 (6.95%).
- Distance: planned 1.059; traveled 4.129.
- Asteroid contact steps: 0.
- Simulation runtime: 1853.19 ms.
- Artifacts: [YAML](02/02_stats.yaml), [path](02/02_ship_simple.png), [boosters](02/02_booster.png), [full ship](02/02_ship_full.png).

## Case 03: wrap_around — pilot 02 (pid)

- Result: success; stars: 2/2.
- Steps: 3235/4000; fuel: 4315 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 135/3235 (4.17%).
- Distance: planned 0.592; traveled 7.451.
- Asteroid contact steps: 0.
- Simulation runtime: 2195.20 ms.
- Artifacts: [YAML](03/02_stats.yaml), [path](03/02_ship_simple.png), [boosters](03/02_booster.png), [full ship](03/02_ship_full.png).

## Case 04: path_optimization — pilot 02 (pid)

- Result: step limit; stars: 3/4.
- Steps: 4000/4000; fuel: 5437 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 134/4000 (3.35%).
- Distance: planned 0.576; traveled 9.343.
- Asteroid contact steps: 0.
- Simulation runtime: 2381.71 ms.
- Artifacts: [YAML](04/02_stats.yaml), [path](04/02_ship_simple.png), [boosters](04/02_booster.png), [full ship](04/02_ship_full.png).

## Case 05: collision_avoidance — pilot 02 (pid)

- Result: step limit; stars: 0/2.
- Steps: 4000/4000; fuel: 5934 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 137/4000 (3.42%).
- Distance: planned 0.506; traveled 6.133.
- Asteroid contact steps: 486.
- Simulation runtime: 2379.84 ms.
- Artifacts: [YAML](05/02_stats.yaml), [path](05/02_ship_simple.png), [boosters](05/02_booster.png), [full ship](05/02_ship_full.png).

## Case 06: multi — pilot 02 (pid)

- Result: step limit; stars: 0/3.
- Steps: 4000/4000; fuel: 5626 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 136/4000 (3.40%).
- Distance: planned 1.061; traveled 7.012.
- Asteroid contact steps: 405.
- Simulation runtime: 2421.74 ms.
- Artifacts: [YAML](06/02_stats.yaml), [path](06/02_ship_simple.png), [boosters](06/02_booster.png), [full ship](06/02_ship_full.png).

## Case 01: straight_line — pilot 03 (advanced)

- Result: success; stars: 1/1.
- Steps: 276/4000; fuel: 532 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 10/276 (3.62%).
- Distance: planned 0.500; traveled 0.473.
- Asteroid contact steps: 0.
- Simulation runtime: 311.45 ms.
- Artifacts: [YAML](01/03_stats.yaml), [path](01/03_ship_simple.png), [boosters](01/03_booster.png), [full ship](01/03_ship_full.png).

## Case 02: turning — pilot 03 (advanced)

- Result: success; stars: 2/2.
- Steps: 1074/4000; fuel: 1550 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 98/1074 (9.12%).
- Distance: planned 1.059; traveled 4.483.
- Asteroid contact steps: 0.
- Simulation runtime: 1467.92 ms.
- Artifacts: [YAML](02/03_stats.yaml), [path](02/03_ship_simple.png), [boosters](02/03_booster.png), [full ship](02/03_ship_full.png).

## Case 03: wrap_around — pilot 03 (advanced)

- Result: success; stars: 2/2.
- Steps: 729/4000; fuel: 1159 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 50/729 (6.86%).
- Distance: planned 0.592; traveled 2.040.
- Asteroid contact steps: 0.
- Simulation runtime: 831.42 ms.
- Artifacts: [YAML](03/03_stats.yaml), [path](03/03_ship_simple.png), [boosters](03/03_booster.png), [full ship](03/03_ship_full.png).

## Case 04: path_optimization — pilot 03 (advanced)

- Result: success; stars: 4/4.
- Steps: 1008/4000; fuel: 1542 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 104/1008 (10.32%).
- Distance: planned 0.576; traveled 1.925.
- Asteroid contact steps: 0.
- Simulation runtime: 1450.02 ms.
- Artifacts: [YAML](04/03_stats.yaml), [path](04/03_ship_simple.png), [boosters](04/03_booster.png), [full ship](04/03_ship_full.png).

## Case 05: collision_avoidance — pilot 03 (advanced)

- Result: success; stars: 2/2.
- Steps: 1067/4000; fuel: 1296 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 134/1067 (12.56%).
- Distance: planned 0.506; traveled 0.744.
- Asteroid contact steps: 180.
- Simulation runtime: 1682.84 ms.
- Artifacts: [YAML](05/03_stats.yaml), [path](05/03_ship_simple.png), [boosters](05/03_booster.png), [full ship](05/03_ship_full.png).

## Case 06: multi — pilot 03 (advanced)

- Result: success; stars: 3/3.
- Steps: 2314/4000; fuel: 2648 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 157/2314 (6.78%).
- Distance: planned 1.061; traveled 4.275.
- Asteroid contact steps: 35.
- Simulation runtime: 2172.53 ms.
- Artifacts: [YAML](06/03_stats.yaml), [path](06/03_ship_simple.png), [boosters](06/03_booster.png), [full ship](06/03_ship_full.png).

## Case 01: straight_line — pilot 04 (mistral)

- Result: success; stars: 1/1.
- Steps: 277/4000; fuel: 518 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 12/277 (4.33%).
- Distance: planned 0.500; traveled 0.474.
- Asteroid contact steps: 0.
- Simulation runtime: 290.80 ms.
- Artifacts: [YAML](01/04_stats.yaml), [path](01/04_ship_simple.png), [boosters](01/04_booster.png), [full ship](01/04_ship_full.png).

## Case 02: turning — pilot 04 (mistral)

- Result: success; stars: 2/2.
- Steps: 2660/4000; fuel: 2573 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 136/2660 (5.11%).
- Distance: planned 1.059; traveled 8.807.
- Asteroid contact steps: 0.
- Simulation runtime: 2055.21 ms.
- Artifacts: [YAML](02/04_stats.yaml), [path](02/04_ship_simple.png), [boosters](02/04_booster.png), [full ship](02/04_ship_full.png).

## Case 03: wrap_around — pilot 04 (mistral)

- Result: step limit; stars: 1/2.
- Steps: 4000/4000; fuel: 3935 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 138/4000 (3.45%).
- Distance: planned 0.592; traveled 7.957.
- Asteroid contact steps: 0.
- Simulation runtime: 2375.69 ms.
- Artifacts: [YAML](03/04_stats.yaml), [path](03/04_ship_simple.png), [boosters](03/04_booster.png), [full ship](03/04_ship_full.png).

## Case 04: path_optimization — pilot 04 (mistral)

- Result: success; stars: 4/4.
- Steps: 3746/4000; fuel: 3718 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 128/3746 (3.42%).
- Distance: planned 0.576; traveled 3.990.
- Asteroid contact steps: 0.
- Simulation runtime: 2342.49 ms.
- Artifacts: [YAML](04/04_stats.yaml), [path](04/04_ship_simple.png), [boosters](04/04_booster.png), [full ship](04/04_ship_full.png).

## Case 05: collision_avoidance — pilot 04 (mistral)

- Result: step limit; stars: 1/2.
- Steps: 4000/4000; fuel: 3995 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 129/4000 (3.23%).
- Distance: planned 0.506; traveled 5.753.
- Asteroid contact steps: 349.
- Simulation runtime: 2397.63 ms.
- Artifacts: [YAML](05/04_stats.yaml), [path](05/04_ship_simple.png), [boosters](05/04_booster.png), [full ship](05/04_ship_full.png).

## Case 06: multi — pilot 04 (mistral)

- Result: step limit; stars: 2/3.
- Steps: 4000/4000; fuel: 3929 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 134/4000 (3.35%).
- Distance: planned 1.061; traveled 4.860.
- Asteroid contact steps: 443.
- Simulation runtime: 2429.94 ms.
- Artifacts: [YAML](06/04_stats.yaml), [path](06/04_ship_simple.png), [boosters](06/04_booster.png), [full ship](06/04_ship_full.png).

## Case 01: straight_line — pilot 05 (gpt)

- Result: step limit; stars: 0/1.
- Steps: 4000/4000; fuel: 0 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 179/4000 (4.47%).
- Distance: planned 0.500; traveled 0.000.
- Asteroid contact steps: 0.
- Simulation runtime: 2558.25 ms.
- Artifacts: [YAML](01/05_stats.yaml), [path](01/05_ship_simple.png), [boosters](01/05_booster.png), [full ship](01/05_ship_full.png).

## Case 02: turning — pilot 05 (gpt)

- Result: step limit; stars: 1/2.
- Steps: 4000/4000; fuel: 3268 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 185/4000 (4.62%).
- Distance: planned 1.059; traveled 21.331.
- Asteroid contact steps: 0.
- Simulation runtime: 2659.29 ms.
- Artifacts: [YAML](02/05_stats.yaml), [path](02/05_ship_simple.png), [boosters](02/05_booster.png), [full ship](02/05_ship_full.png).

## Case 03: wrap_around — pilot 05 (gpt)

- Result: step limit; stars: 0/2.
- Steps: 4000/4000; fuel: 2864 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 211/4000 (5.28%).
- Distance: planned 0.592; traveled 17.962.
- Asteroid contact steps: 0.
- Simulation runtime: 2729.50 ms.
- Artifacts: [YAML](03/05_stats.yaml), [path](03/05_ship_simple.png), [boosters](03/05_booster.png), [full ship](03/05_ship_full.png).

## Case 04: path_optimization — pilot 05 (gpt)

- Result: step limit; stars: 3/4.
- Steps: 4000/4000; fuel: 3372 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 215/4000 (5.38%).
- Distance: planned 0.576; traveled 19.147.
- Asteroid contact steps: 0.
- Simulation runtime: 2742.77 ms.
- Artifacts: [YAML](04/05_stats.yaml), [path](04/05_ship_simple.png), [boosters](04/05_booster.png), [full ship](04/05_ship_full.png).

## Case 05: collision_avoidance — pilot 05 (gpt)

- Result: step limit; stars: 1/2.
- Steps: 4000/4000; fuel: 3306 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 210/4000 (5.25%).
- Distance: planned 0.506; traveled 15.386.
- Asteroid contact steps: 47.
- Simulation runtime: 2769.05 ms.
- Artifacts: [YAML](05/05_stats.yaml), [path](05/05_ship_simple.png), [boosters](05/05_booster.png), [full ship](05/05_ship_full.png).

## Case 06: multi — pilot 05 (gpt)

- Result: step limit; stars: 0/3.
- Steps: 4000/4000; fuel: 2716 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 221/4000 (5.53%).
- Distance: planned 1.061; traveled 4.202.
- Asteroid contact steps: 1264.
- Simulation runtime: 2762.85 ms.
- Artifacts: [YAML](06/05_stats.yaml), [path](06/05_ship_simple.png), [boosters](06/05_booster.png), [full ship](06/05_ship_full.png).

## Case 01: straight_line — pilot 06 (gemini)

- Result: success; stars: 1/1.
- Steps: 276/4000; fuel: 536 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 8/276 (2.90%).
- Distance: planned 0.500; traveled 0.474.
- Asteroid contact steps: 0.
- Simulation runtime: 288.97 ms.
- Artifacts: [YAML](01/06_stats.yaml), [path](01/06_ship_simple.png), [boosters](01/06_booster.png), [full ship](01/06_ship_full.png).

## Case 02: turning — pilot 06 (gemini)

- Result: success; stars: 2/2.
- Steps: 1607/4000; fuel: 1970 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 124/1607 (7.72%).
- Distance: planned 1.059; traveled 2.226.
- Asteroid contact steps: 0.
- Simulation runtime: 1734.14 ms.
- Artifacts: [YAML](02/06_stats.yaml), [path](02/06_ship_simple.png), [boosters](02/06_booster.png), [full ship](02/06_ship_full.png).

## Case 03: wrap_around — pilot 06 (gemini)

- Result: success; stars: 2/2.
- Steps: 1203/4000; fuel: 1468 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 115/1203 (9.56%).
- Distance: planned 0.592; traveled 1.542.
- Asteroid contact steps: 0.
- Simulation runtime: 1607.60 ms.
- Artifacts: [YAML](03/06_stats.yaml), [path](03/06_ship_simple.png), [boosters](03/06_booster.png), [full ship](03/06_ship_full.png).

## Case 04: path_optimization — pilot 06 (gemini)

- Result: success; stars: 4/4.
- Steps: 1160/4000; fuel: 856 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 116/1160 (10.00%).
- Distance: planned 0.576; traveled 0.773.
- Asteroid contact steps: 0.
- Simulation runtime: 1602.37 ms.
- Artifacts: [YAML](04/06_stats.yaml), [path](04/06_ship_simple.png), [boosters](04/06_booster.png), [full ship](04/06_ship_full.png).

## Case 05: collision_avoidance — pilot 06 (gemini)

- Result: success; stars: 2/2.
- Steps: 1221/4000; fuel: 1293 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 122/1221 (9.99%).
- Distance: planned 0.506; traveled 1.233.
- Asteroid contact steps: 186.
- Simulation runtime: 1616.24 ms.
- Artifacts: [YAML](05/06_stats.yaml), [path](05/06_ship_simple.png), [boosters](05/06_booster.png), [full ship](05/06_ship_full.png).

## Case 06: multi — pilot 06 (gemini)

- Result: success; stars: 3/3.
- Steps: 3376/4000; fuel: 3442 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 131/3376 (3.88%).
- Distance: planned 1.061; traveled 3.499.
- Asteroid contact steps: 317.
- Simulation runtime: 2279.08 ms.
- Artifacts: [YAML](06/06_stats.yaml), [path](06/06_ship_simple.png), [boosters](06/06_booster.png), [full ship](06/06_ship_full.png).
