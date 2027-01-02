# Autopilot evaluation

[Comparison image](report.png) · [HTML comparison](report.html)

Physics uses the unchanged Starlight Rust modules. YAML cases configure the ship start, stars, and optional asteroid discs. The ship blueprint is read at runtime.

## Controllers

- Naive: binary heading-error steering.
- PID: proportional, integral, and derivative heading control with binary pulse modulation.
- Advanced: toroidal visibility graph and receding-horizon beam search over binary thrust sequences. Predictions use the unchanged engine, prioritizing star lighting while penalizing collisions, velocity error, and rotation.
- Mistral: single-start nearest-neighbor routing refined with seeded simulated annealing, predictive velocity steering, and asteroid avoidance.
- GPT: multi-start nearest-neighbor routing refined with 2-opt, followed by receding-horizon beam search using the unchanged engine. Predictions prioritize target lighting and score estimated travel time, lateral velocity, heading, obstacle clearance, and contacts.
- Gemini: Held–Karp routing for up to 12 stars and nearest-neighbor routing refined with 2-opt for larger cases, followed by toroidal clearance-grid A* navigation, kinematic attitude control, and predictive collision avoidance.

Each pilot independently selects an open star visit order using toroidal center-to-center distance. Naive, PID, and Advanced search for the minimum-distance order exhaustively; Mistral refines a nearest-neighbor route with simulated annealing; GPT uses multi-start nearest-neighbor routes refined with 2-opt; Gemini uses Held–Karp through 12 stars and nearest-neighbor plus 2-opt above that. Naive, PID, and Advanced compute obstacle-clearance waypoints; Mistral avoids asteroids around a predicted ship position; GPT evaluates clearance and contacts during prediction; Gemini combines clearance-grid A* waypoints with kinematic steering and predictive avoidance.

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