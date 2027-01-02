# pilot_04_mistral — design notes

## Route planning
Simulated annealing TSP on the torus. Initialized with nearest-neighbor,
then refined with random segment-reversal and swap moves accepted via the
Metropolis criterion. A deterministic LCG (seeded constant) keeps results
reproducible across runs. Torus distance uses wrapped deltas so the wrap-
around topology is respected natively.

## Navigation
- Velocity is estimated from consecutive center positions with asymmetric
  exponential smoothing (0.6/0.4) to reduce jitter.
- Obstacle avoidance samples 4 points along the predicted trajectory
  (velocity * LOOKAHEAD_STEPS * frac). Each asteroid contributes a repulsive
  vector with quadratic falloff weighted by how early along the path it lies.
- The guidance vector blends target direction with avoidance, normalized.
- Speed is adaptive: MAX_SPEED * clearance * (0.3 + 0.7 * distance_factor),
  so the ship slows near obstacles and near the final target but keeps a
  minimum cruise fraction.
- Steering prefers the acceleration direction (to damp velocity error) and
  falls back to the guide direction. Heading error beyond tolerance fires a
  single turning booster; otherwise both boosters fire when acceleration is
  needed.

## Why these choices
SA finds shorter tours than pure 2-opt for larger star counts. Multi-point
avoidance reacts earlier and more smoothly than a single lookahead point.
Adaptive speed trades a little cruise speed for significantly fewer collision
steps, which is what the step-limited evaluation rewards.