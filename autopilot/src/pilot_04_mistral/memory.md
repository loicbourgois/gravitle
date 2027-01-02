# pilot_04_mistral — design notes

## Route planning
- Exact open-tour TSP (no return leg) via Held–Karp dynamic programming,
  O(2^n · n^2), on torus distances for up to 13 stars. Test cases stay well
  below that, so the visiting order is provably optimal rather than
  heuristic; wrap-around edges are native because distances use wrapped
  deltas.
- Larger inputs fall back to simulated annealing: nearest-neighbor seed,
  random segment-reversal and swap moves, Metropolis acceptance with a
  deterministic LCG (fixed seed) for reproducibility, then a
  deterministic 2-opt polish that removes leftover crossings.

## Navigation
- Velocity is estimated from consecutive center positions with
  exponential smoothing (0.6/0.4).
- Predictive avoidance samples 6 points along the coasting trajectory
  (velocity * LOOKAHEAD_STEPS * frac). The avoidance radius grows with
  speed, so fast approaches react earlier. Repulsion is quadratic in
  clearance and weighted by how early along the path the obstacle lies.
- The guidance vector blends target direction with avoidance, then
  normalizes.
- Speed profile: min(MAX_SPEED, sqrt(2 * BRAKE_ACCEL * target_distance)),
  scaled by obstacle clearance and by heading error (slow down to turn).
  The braking-limited term lets the ship cruise fast and still arrive at
  the star at crawl speed instead of orbiting it.
- Heading control is distance-aware: far from the target the tolerance
  widens up to ~0.45 rad, so both boosters keep firing and pursuit
  guidance closes the error while accelerating — faster than turning in
  place. Within CRUISE_DISTANCE of the target the tolerance tightens back
  to 0.05 rad for a precise arrival.
- Small aligned corrections are duty-cycled (both boosters every other
  step when the needed acceleration is below one booster's thrust), so
  the ship can hold a slow crawl instead of oscillating around the star.
- Heading error beyond tolerance fires a single booster (turn while still
  thrusting); when aligned and acceleration is needed, both boosters fire.

## Why these choices
An optimal route removes all avoidable travel distance. At step level,
firing both boosters through moderate heading errors maximizes the time
spent at full acceleration — the dominant cost in a step-limited run is
turn-in-place time, not cruise speed — while the braking profile and the
tight near-target tolerance prevent overshoot. Speed-aware predictive
avoidance reacts before contact, minimizing asteroid_contact_steps.