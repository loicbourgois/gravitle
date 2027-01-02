# pilot_04_mistral — design notes

## Route planning
- Exact open-tour TSP (no return leg) via Held–Karp dynamic programming,
  O(2^n · n^2), on torus distances for up to 13 stars.
- Larger inputs use simulated annealing with a nearest-neighbor seed,
  deterministic random moves, and a fixed seed for reproducibility, followed
  by deterministic 2-opt polish.

## Navigation
- Velocity and heading rate are estimated from consecutive states and divided
  by the elapsed world-step count, so an aborted or delayed step does not get
  interpreted as one full step of motion. Both estimates are smoothed.
- Steering predicts heading three steps ahead to damp angular oscillation.
- Predictive avoidance samples eight points along the coasting trajectory.
  Threatening asteroid particles contribute repulsion plus a tangent pointing
  toward the target side.
- The summed avoidance vector is normalized before blending. Its influence is
  therefore bounded by AVOIDANCE_BLEND_CAP instead of growing with the number
  of nearby asteroid particles.
- Heading tolerance remains tight at every distance. Outside that tolerance a
  single booster supplies corrective torque; once aligned, both boosters can
  supply thrust. Small aligned corrections are duty-cycled.
- Speed uses the braking profile only outside the ship radius. Inside that
  radius, MIN_APPROACH_SPEED keeps the ship moving through the lighting area;
  stopping at the star center is unnecessary because success requires contact,
n  not zero velocity.
- Velocity-error tracking handles acceleration, braking, and tangential-drift
  cancellation with one continuous control signal.

## Obstacle recovery
- Tangent avoidance and the nonzero minimum speed preserve authority to leave
  obstacle pockets.
- Timed tangential escape bursts are not used: near a target they could turn a
  recoverable approach into a repeated orbit and add substantial path length.