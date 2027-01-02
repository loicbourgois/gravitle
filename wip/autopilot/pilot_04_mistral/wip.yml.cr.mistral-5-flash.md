# Reasoning

Pilot 04 fails cases 02, 04, 05, and 06 in the supplied report, with substantial asteroid contact in cases 05 and 06. Two control behaviors contribute to this:

- `desired_speed` applies `MIN_APPROACH_SPEED` after braking, heading, and obstacle limits, overriding those limits near targets.
- Velocity-error steering also handles overspeed braking. Near a target, tangential velocity can therefore produce prolonged orbiting instead of a decisive braking phase.

The changes below separate overspeed braking from normal guidance and make final-approach speed yield to obstacle clearance and heading error while retaining a small nonzero recovery speed. Route planning and reference files remain unchanged. No TODO markers were present in the supplied pilot 04 source.

# Executive summary

- Add explicit braking opposite the measured velocity when overspeed.
- Prevent minimum approach speed from overriding obstacle and steering limits.
- Strengthen obstacle slowdown and update pilot 04’s design notes.
- Evaluation review is required after these control changes.

# Updates


## file://./../../../../gravitle/autopilot/src/pilot_04_mistral/mod.rs


### Add a speed tolerance for explicit braking
```rust
const MIN_LOOKAHEAD_SPEED: f64 = 0.004;
const MIN_APPROACH_SPEED: f64 = 0.002;
const SPEED_TOLERANCE: f64 = 0.00025;
const HEADING_TOLERANCE: f64 = 0.05;
```


### Replace target steering with separate braking and guidance phases
```rust
    pub(super) fn command(
        &mut self,
        world: &World,
        blueprint: &ShipBlueprint,
        target: [f64; 2],
        _asteroids: &[Asteroid],
        ship_radius: f64,
    ) -> [bool; 2] {
        let state = ship_state(world, blueprint);
        let elapsed = self.previous_step.map_or(1.0, |previous_step| {
            f64::from(world.step.saturating_sub(previous_step).max(1))
        });

        if let Some(previous) = self.previous_center {
            let measured = delta(previous, state.center);
            self.velocity = [
                self.velocity[0] * (1.0 - VELOCITY_SMOOTHING)
                    + measured[0] / elapsed * VELOCITY_SMOOTHING,
                self.velocity[1] * (1.0 - VELOCITY_SMOOTHING)
                    + measured[1] / elapsed * VELOCITY_SMOOTHING,
            ];
        }
        self.previous_center = Some(state.center);
        self.previous_step = Some(world.step);

        if let Some(previous) = self.previous_heading {
            let measured = wrap_angle(state.heading - previous) / elapsed;
            self.heading_rate = self.heading_rate
                * (1.0 - HEADING_SMOOTHING)
                + measured * HEADING_SMOOTHING;
        }
        self.previous_heading = Some(state.heading);

        let target_delta = delta(state.center, target);
        let target_distance = norm(target_delta);
        let target_direction = if target_distance > f64::EPSILON {
            [
                target_delta[0] / target_distance,
                target_delta[1] / target_distance,
            ]
        } else {
            [0.0; 2]
        };

        let (avoidance, max_strength) = avoidance_vector(
            world,
            state.center,
            self.velocity,
            target_direction,
            ship_radius,
        );
        let guide = guidance_vector(target_direction, avoidance, max_strength);
        let desired_speed = desired_speed(
            target_distance,
            ship_radius,
            max_strength,
            guide[0].atan2(guide[1]),
            state.heading,
        );
        let desired_velocity = [
            guide[0] * desired_speed,
            guide[1] * desired_speed,
        ];

        let (steering, correction) = steering_command(
            self.velocity,
            desired_velocity,
            guide,
            desired_speed,
        );

        let desired_heading = if norm(steering) > f64::EPSILON {
            steering[0].atan2(steering[1])
        } else {
            state.heading
        };
        let predicted_heading =
            state.heading + self.heading_rate * HEADING_PREDICTION_STEPS;
        let error = wrap_angle(desired_heading - predicted_heading);

        select_boosters(error, correction, &mut self.thrust_phase)
    }
```


### Add the explicit overspeed braking selector
```rust
/// Overspeed uses a dedicated braking direction opposite the current
/// velocity. Otherwise, velocity-error steering accelerates along the guide
/// and cancels drift without continuously reversing near the target.
fn steering_command(
    velocity: [f64; 2],
    desired_velocity: [f64; 2],
    guide: [f64; 2],
    desired_speed: f64,
) -> ([f64; 2], f64) {
    let speed = norm(velocity);
    if speed > f64::EPSILON && speed > desired_speed + SPEED_TOLERANCE {
        return (
            [-velocity[0] / speed, -velocity[1] / speed],
            speed - desired_speed,
        );
    }

    let velocity_error = [
        desired_velocity[0] - velocity[0],
        desired_velocity[1] - velocity[1],
    ];
    let correction = norm(velocity_error);
    let steering = if correction > f64::EPSILON {
        [
            velocity_error[0] / correction,
            velocity_error[1] / correction,
        ]
    } else {
        guide
    };

    (steering, correction)
}
```


### Make approach speed respect braking, heading, and obstacle limits
```rust
fn desired_speed(
    target_distance: f64,
    ship_radius: f64,
    max_strength: f64,
    guide_heading: f64,
    heading: f64,
) -> f64 {
    let braking_distance = (target_distance - ship_radius).max(0.0);
    let brake_speed = (2.0 * BRAKE_ACCEL * braking_distance).sqrt();
    let turn_error = wrap_angle(guide_heading - heading).abs() / PI;
    let clearance = 1.0 - max_strength.min(1.0);
    let obstacle_factor = clearance.max(0.1);
    let cruise_speed =
        MAX_SPEED * obstacle_factor * (1.0 - 0.5 * turn_error);

    // Preserve a small crawl for target contact and obstacle recovery, but
    // never let it override the cruise, heading, or obstacle restrictions.
    let approach_speed = (MIN_APPROACH_SPEED * clearance * (1.0 - turn_error))
        .max(MIN_APPROACH_SPEED * 0.25);

    cruise_speed.min(brake_speed.max(approach_speed))
}
```


## file://./../../../../gravitle/autopilot/src/pilot_04_mistral/memory.md


### Update the control notes and fix the truncated sentence
```md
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
- Overspeed uses an explicit braking phase opposite the measured velocity.
  At or below the desired speed, velocity-error tracking handles acceleration
  and tangential-drift cancellation.
- Heading tolerance remains tight at every distance. Outside that tolerance a
  single booster supplies corrective torque; once aligned, both boosters can
  supply thrust. Small aligned corrections are duty-cycled.
- Speed uses the braking profile only outside the ship radius. Final-approach
  crawl is scaled by obstacle clearance and heading error, capped by cruise
  speed, and retains a small nonzero floor for contact and obstacle recovery.
  Obstacle clearance can reduce cruise speed to ten percent.
- Stopping at the star center is unnecessary because success requires contact,
  not zero velocity.

## Obstacle recovery
- Tangent avoidance and the nonzero minimum speed preserve authority to leave
  obstacle pockets.
- Timed tangential escape bursts are not used: near a target they could turn a
  recoverable approach into a repeated orbit and add substantial path length.
```

# Status

REVIEW