# Autopilot evaluation

[Comparison image](report.png) · [HTML comparison](report.html) · [YML summary](report.yml) · [TSV summary](report.tsv)

The YML and TSV summaries contain one high-level record per case/pilot, including success, steps, aborted-step percentage, stars, fuel, distance, contacts, and runtime. Detailed targets and final positions remain in per-run YAML.

## Controllers

- Naive: binary heading-error steering.
- PID: proportional, integral, and derivative heading control with binary pulse modulation.
- Advanced: toroidal visibility graph and receding-horizon beam search over binary thrust sequences. Predictions use the unchanged engine, prioritizing star lighting while penalizing collisions, velocity error, and rotation.
- Mistral: Held–Karp routing for up to 13 stars; nearest-neighbor initialization refined with seeded simulated annealing and 2-opt for larger cases; predictive velocity steering and asteroid avoidance.
- GPT: multi-start nearest-neighbor routing refined with 2-opt, followed by receding-horizon beam search using the unchanged engine. Predictions prioritize target lighting and score estimated travel time, lateral velocity, heading, obstacle clearance, and contacts.
- Gemini: Held–Karp routing for up to 12 stars and nearest-neighbor routing refined with 2-opt for larger cases, followed by toroidal clearance-grid A* navigation, kinematic attitude control, and predictive collision avoidance.

Routing runs inside the first timed simulation step, never before startup.

Advanced holds each selected command for eight steps. During those steps,
it searches from the engine-predicted state at the next control boundary.
Each call advances at most 256 rollout steps, plus an eight-step lead-in
when starting a search. Initial steering fires boosters while the first
search runs. Target changes and asteroid contacts invalidate pending
searches. The evaluator still enforces the wall-clock limit.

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
- Steps: 279/2000; fuel: 540 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 9/279 (3.23%).
- Distance: planned 0.500; traveled 0.474.
- Asteroid contact steps: 0.
- Simulation runtime: 227.74 ms.
- Artifacts: [YAML](01/01_stats.yaml), [path](01/01_ship_simple.png), [boosters](01/01_booster.png), [full ship](01/01_ship_full.png).

## Case 02: turning — pilot 01 (naive)

- Result: success; stars: 2/2.
- Steps: 768/2000; fuel: 715 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 76/768 (9.90%).
- Distance: planned 1.059; traveled 1.652.
- Asteroid contact steps: 0.
- Simulation runtime: 892.48 ms.
- Artifacts: [YAML](02/01_stats.yaml), [path](02/01_ship_simple.png), [boosters](02/01_booster.png), [full ship](02/01_ship_full.png).

## Case 03: wrap_around — pilot 01 (naive)

- Result: step limit; stars: 1/2.
- Steps: 2000/2000; fuel: 1952 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 92/2000 (4.60%).
- Distance: planned 0.592; traveled 2.178.
- Asteroid contact steps: 0.
- Simulation runtime: 1271.57 ms.
- Artifacts: [YAML](03/01_stats.yaml), [path](03/01_ship_simple.png), [boosters](03/01_booster.png), [full ship](03/01_ship_full.png).

## Case 04: path_optimization — pilot 01 (naive)

- Result: step limit; stars: 1/4.
- Steps: 2000/2000; fuel: 1962 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 91/2000 (4.55%).
- Distance: planned 0.576; traveled 1.583.
- Asteroid contact steps: 0.
- Simulation runtime: 1280.51 ms.
- Artifacts: [YAML](04/01_stats.yaml), [path](04/01_ship_simple.png), [boosters](04/01_booster.png), [full ship](04/01_ship_full.png).

## Case 05: collision_avoidance — pilot 01 (naive)

- Result: step limit; stars: 1/2.
- Steps: 2000/2000; fuel: 1957 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 92/2000 (4.60%).
- Distance: planned 0.506; traveled 1.624.
- Asteroid contact steps: 201.
- Simulation runtime: 1282.60 ms.
- Artifacts: [YAML](05/01_stats.yaml), [path](05/01_ship_simple.png), [boosters](05/01_booster.png), [full ship](05/01_ship_full.png).

## Case 01: straight_line — pilot 02 (pid)

- Result: success; stars: 1/1.
- Steps: 282/2000; fuel: 535 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 7/282 (2.48%).
- Distance: planned 0.500; traveled 0.472.
- Asteroid contact steps: 0.
- Simulation runtime: 214.54 ms.
- Artifacts: [YAML](01/02_stats.yaml), [path](01/02_ship_simple.png), [boosters](01/02_booster.png), [full ship](01/02_ship_full.png).

## Case 02: turning — pilot 02 (pid)

- Result: step limit; stars: 0/2.
- Steps: 2000/2000; fuel: 2928 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 90/2000 (4.50%).
- Distance: planned 1.059; traveled 4.583.
- Asteroid contact steps: 0.
- Simulation runtime: 1278.52 ms.
- Artifacts: [YAML](02/02_stats.yaml), [path](02/02_ship_simple.png), [boosters](02/02_booster.png), [full ship](02/02_ship_full.png).

## Case 03: wrap_around — pilot 02 (pid)

- Result: step limit; stars: 0/2.
- Steps: 2000/2000; fuel: 2865 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 90/2000 (4.50%).
- Distance: planned 0.592; traveled 4.209.
- Asteroid contact steps: 0.
- Simulation runtime: 1278.85 ms.
- Artifacts: [YAML](03/02_stats.yaml), [path](03/02_ship_simple.png), [boosters](03/02_booster.png), [full ship](03/02_ship_full.png).

## Case 04: path_optimization — pilot 02 (pid)

- Result: step limit; stars: 3/4.
- Steps: 2000/2000; fuel: 2828 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 88/2000 (4.40%).
- Distance: planned 0.576; traveled 3.842.
- Asteroid contact steps: 0.
- Simulation runtime: 1302.18 ms.
- Artifacts: [YAML](04/02_stats.yaml), [path](04/02_ship_simple.png), [boosters](04/02_booster.png), [full ship](04/02_ship_full.png).

## Case 05: collision_avoidance — pilot 02 (pid)

- Result: step limit; stars: 0/2.
- Steps: 2000/2000; fuel: 2816 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 91/2000 (4.55%).
- Distance: planned 0.506; traveled 2.000.
- Asteroid contact steps: 548.
- Simulation runtime: 1290.31 ms.
- Artifacts: [YAML](05/02_stats.yaml), [path](05/02_ship_simple.png), [boosters](05/02_booster.png), [full ship](05/02_ship_full.png).

## Case 01: straight_line — pilot 03 (advanced)

- Result: success; stars: 1/1.
- Steps: 278/2000; fuel: 536 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 10/278 (3.60%).
- Distance: planned 0.500; traveled 0.472.
- Asteroid contact steps: 0.
- Simulation runtime: 229.44 ms.
- Artifacts: [YAML](01/03_stats.yaml), [path](01/03_ship_simple.png), [boosters](01/03_booster.png), [full ship](01/03_ship_full.png).

## Case 02: turning — pilot 03 (advanced)

- Result: success; stars: 2/2.
- Steps: 1150/2000; fuel: 1586 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 79/1150 (6.87%).
- Distance: planned 1.059; traveled 4.506.
- Asteroid contact steps: 0.
- Simulation runtime: 1035.86 ms.
- Artifacts: [YAML](02/03_stats.yaml), [path](02/03_ship_simple.png), [boosters](02/03_booster.png), [full ship](02/03_ship_full.png).

## Case 03: wrap_around — pilot 03 (advanced)

- Result: success; stars: 2/2.
- Steps: 736/2000; fuel: 1124 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 78/736 (10.60%).
- Distance: planned 0.592; traveled 2.039.
- Asteroid contact steps: 0.
- Simulation runtime: 878.96 ms.
- Artifacts: [YAML](03/03_stats.yaml), [path](03/03_ship_simple.png), [boosters](03/03_booster.png), [full ship](03/03_ship_full.png).

## Case 04: path_optimization — pilot 03 (advanced)

- Result: success; stars: 4/4.
- Steps: 902/2000; fuel: 1207 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 84/902 (9.31%).
- Distance: planned 0.576; traveled 2.092.
- Asteroid contact steps: 0.
- Simulation runtime: 959.10 ms.
- Artifacts: [YAML](04/03_stats.yaml), [path](04/03_ship_simple.png), [boosters](04/03_booster.png), [full ship](04/03_ship_full.png).

## Case 05: collision_avoidance — pilot 03 (advanced)

- Result: success; stars: 2/2.
- Steps: 1302/2000; fuel: 1610 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 106/1302 (8.14%).
- Distance: planned 0.506; traveled 1.016.
- Asteroid contact steps: 234.
- Simulation runtime: 1214.04 ms.
- Artifacts: [YAML](05/03_stats.yaml), [path](05/03_ship_simple.png), [boosters](05/03_booster.png), [full ship](05/03_ship_full.png).

## Case 01: straight_line — pilot 04 (mistral)

- Result: success; stars: 1/1.
- Steps: 278/2000; fuel: 538 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 7/278 (2.52%).
- Distance: planned 0.500; traveled 0.472.
- Asteroid contact steps: 0.
- Simulation runtime: 213.01 ms.
- Artifacts: [YAML](01/04_stats.yaml), [path](01/04_ship_simple.png), [boosters](01/04_booster.png), [full ship](01/04_ship_full.png).

## Case 02: turning — pilot 04 (mistral)

- Result: step limit; stars: 1/2.
- Steps: 2000/2000; fuel: 2357 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 87/2000 (4.35%).
- Distance: planned 1.059; traveled 7.612.
- Asteroid contact steps: 0.
- Simulation runtime: 1296.71 ms.
- Artifacts: [YAML](02/04_stats.yaml), [path](02/04_ship_simple.png), [boosters](02/04_booster.png), [full ship](02/04_ship_full.png).

## Case 03: wrap_around — pilot 04 (mistral)

- Result: step limit; stars: 1/2.
- Steps: 2000/2000; fuel: 2138 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 89/2000 (4.45%).
- Distance: planned 0.592; traveled 1.782.
- Asteroid contact steps: 0.
- Simulation runtime: 1284.02 ms.
- Artifacts: [YAML](03/04_stats.yaml), [path](03/04_ship_simple.png), [boosters](03/04_booster.png), [full ship](03/04_ship_full.png).

## Case 04: path_optimization — pilot 04 (mistral)

- Result: step limit; stars: 1/4.
- Steps: 2000/2000; fuel: 2092 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 85/2000 (4.25%).
- Distance: planned 0.576; traveled 1.397.
- Asteroid contact steps: 0.
- Simulation runtime: 1261.35 ms.
- Artifacts: [YAML](04/04_stats.yaml), [path](04/04_ship_simple.png), [boosters](04/04_booster.png), [full ship](04/04_ship_full.png).

## Case 05: collision_avoidance — pilot 04 (mistral)

- Result: step limit; stars: 1/2.
- Steps: 2000/2000; fuel: 2204 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 86/2000 (4.30%).
- Distance: planned 0.506; traveled 2.884.
- Asteroid contact steps: 111.
- Simulation runtime: 1282.69 ms.
- Artifacts: [YAML](05/04_stats.yaml), [path](05/04_ship_simple.png), [boosters](05/04_booster.png), [full ship](05/04_ship_full.png).

## Case 01: straight_line — pilot 05 (gpt)

- Result: success; stars: 1/1.
- Steps: 448/2000; fuel: 392 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 194/448 (43.30%).
- Distance: planned 0.500; traveled 0.472.
- Asteroid contact steps: 0.
- Simulation runtime: 1253.65 ms.
- Artifacts: [YAML](01/05_stats.yaml), [path](01/05_ship_simple.png), [boosters](01/05_booster.png), [full ship](01/05_ship_full.png).

## Case 02: turning — pilot 05 (gpt)

- Result: success; stars: 2/2.
- Steps: 1307/2000; fuel: 1551 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 235/1307 (17.98%).
- Distance: planned 1.059; traveled 2.129.
- Asteroid contact steps: 0.
- Simulation runtime: 1633.95 ms.
- Artifacts: [YAML](02/05_stats.yaml), [path](02/05_ship_simple.png), [boosters](02/05_booster.png), [full ship](02/05_ship_full.png).

## Case 03: wrap_around — pilot 05 (gpt)

- Result: success; stars: 2/2.
- Steps: 1470/2000; fuel: 1493 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 251/1470 (17.07%).
- Distance: planned 0.592; traveled 2.490.
- Asteroid contact steps: 0.
- Simulation runtime: 1662.72 ms.
- Artifacts: [YAML](03/05_stats.yaml), [path](03/05_ship_simple.png), [boosters](03/05_booster.png), [full ship](03/05_ship_full.png).

## Case 04: path_optimization — pilot 05 (gpt)

- Result: success; stars: 4/4.
- Steps: 1858/2000; fuel: 1945 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 266/1858 (14.32%).
- Distance: planned 0.576; traveled 2.740.
- Asteroid contact steps: 0.
- Simulation runtime: 1826.04 ms.
- Artifacts: [YAML](04/05_stats.yaml), [path](04/05_ship_simple.png), [boosters](04/05_booster.png), [full ship](04/05_ship_full.png).

## Case 05: collision_avoidance — pilot 05 (gpt)

- Result: step limit; stars: 1/2.
- Steps: 2000/2000; fuel: 1087 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 1020/2000 (51.00%).
- Distance: planned 0.506; traveled 1.225.
- Asteroid contact steps: 1069.
- Simulation runtime: 4035.37 ms.
- Artifacts: [YAML](05/05_stats.yaml), [path](05/05_ship_simple.png), [boosters](05/05_booster.png), [full ship](05/05_ship_full.png).

## Case 01: straight_line — pilot 06 (gemini)

- Result: success; stars: 1/1.
- Steps: 279/2000; fuel: 539 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 9/279 (3.23%).
- Distance: planned 0.500; traveled 0.475.
- Asteroid contact steps: 0.
- Simulation runtime: 220.35 ms.
- Artifacts: [YAML](01/06_stats.yaml), [path](01/06_ship_simple.png), [boosters](01/06_booster.png), [full ship](01/06_ship_full.png).

## Case 02: turning — pilot 06 (gemini)

- Result: success; stars: 2/2.
- Steps: 1204/2000; fuel: 1682 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 81/1204 (6.73%).
- Distance: planned 1.059; traveled 2.930.
- Asteroid contact steps: 0.
- Simulation runtime: 1039.43 ms.
- Artifacts: [YAML](02/06_stats.yaml), [path](02/06_ship_simple.png), [boosters](02/06_booster.png), [full ship](02/06_ship_full.png).

## Case 03: wrap_around — pilot 06 (gemini)

- Result: success; stars: 2/2.
- Steps: 1510/2000; fuel: 1767 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 84/1510 (5.56%).
- Distance: planned 0.592; traveled 2.594.
- Asteroid contact steps: 0.
- Simulation runtime: 1102.97 ms.
- Artifacts: [YAML](03/06_stats.yaml), [path](03/06_ship_simple.png), [boosters](03/06_booster.png), [full ship](03/06_ship_full.png).

## Case 04: path_optimization — pilot 06 (gemini)

- Result: success; stars: 4/4.
- Steps: 1333/2000; fuel: 1539 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 78/1333 (5.85%).
- Distance: planned 0.576; traveled 2.389.
- Asteroid contact steps: 0.
- Simulation runtime: 1086.80 ms.
- Artifacts: [YAML](04/06_stats.yaml), [path](04/06_ship_simple.png), [boosters](04/06_booster.png), [full ship](04/06_ship_full.png).

## Case 05: collision_avoidance — pilot 06 (gemini)

- Result: success; stars: 2/2.
- Steps: 1616/2000; fuel: 1717 booster-ticks.
- Steps aborted by the `ms_per_step` limit: 87/1616 (5.38%).
- Distance: planned 0.506; traveled 1.406.
- Asteroid contact steps: 601.
- Simulation runtime: 1189.56 ms.
- Artifacts: [YAML](05/06_stats.yaml), [path](05/06_ship_simple.png), [boosters](05/06_booster.png), [full ship](05/06_ship_full.png).
