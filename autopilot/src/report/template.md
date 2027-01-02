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
