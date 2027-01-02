# Reasoning

The guidance heuristic assumes thrust follows the headlight-based heading. Starlight instead accelerates boosters away from their linked neighbors. Derive thrust direction and magnitude from that geometry so predicted travel and turning costs use the correct reference.

Exact physics rollouts, search limits, and command caching remain unchanged.

# Executive summary

- Correct pilot #05’s thrust-based guidance estimates.
- Keep navigation logic isolated to pilot #05.
- No tests added. Lint and evaluations were not run.

# Updates

## file://./../../../../gravitle/autopilot/src/pilot_05_gpt/mod.rs

### Replace `angular_motion` with geometry-based motion estimates

```rust
fn motion_estimate(
    world: &World,
    blueprint: &ShipBlueprint,
    center: [f64; 2],
    velocity: [f64; 2],
) -> ([f64; 2], f64, f64) {
    let ship = &particles(world)[..blueprint.parts.len()];
    let count = ship.len() as f64;
    let offset = |particle: &Particle| {
        [
            maths::torus_delta(f64::from(particle.p.x) - center[0]),
            maths::torus_delta(f64::from(particle.p.y) - center[1]),
        ]
    };

    let mut inertia = 0.0;
    let mut angular_momentum = 0.0;

    for particle in ship {
        let position = offset(particle);
        let relative_velocity = [
            f64::from(particle.p.x - particle.pp.x) - velocity[0],
            f64::from(particle.p.y - particle.pp.y) - velocity[1],
        ];
        inertia += position[0] * position[0]
            + position[1] * position[1];
        angular_momentum += position[0] * relative_velocity[1]
            - position[1] * relative_velocity[0];
    }

    let inertia = inertia.max(1.0e-12);
    let mut linear_acceleration = [0.0_f64; 2];
    let mut angular_accelerations = [0.0_f64; 2];

    for (side, index) in blueprint.boosters.into_iter().enumerate() {
        let booster = &ship[index as usize];
        let mut direction = [0.0; 2];

        for &(left, right) in &blueprint.links {
            let neighbor_index = if left == index {
                right
            } else if right == index {
                left
            } else {
                continue;
            };
            let neighbor = &ship[neighbor_index as usize];

            direction[0] += maths::torus_delta(
                f64::from(neighbor.p.x) - f64::from(booster.p.x),
            );
            direction[1] += maths::torus_delta(
                f64::from(neighbor.p.y) - f64::from(booster.p.y),
            );
        }

        let length = direction[0].hypot(direction[1]);
        if length > 1.0e-12 {
            // Starlight accelerates boosters away from linked neighbors.
            let thrust = [
                -0.0001 * direction[0] / length,
                -0.0001 * direction[1] / length,
            ];
            linear_acceleration[0] += thrust[0] / count;
            linear_acceleration[1] += thrust[1] / count;

            let position = offset(booster);

            // Heading uses atan2(x, y), opposite to cross-product rotation.
            angular_accelerations[side] = (
                position[1] * thrust[0] - position[0] * thrust[1]
            ) / inertia;
        }
    }

    let angular_acceleration = angular_accelerations[0]
        .abs()
        .max(angular_accelerations[1].abs())
        .max((angular_accelerations[0] + angular_accelerations[1]).abs())
        .max(1.0e-9);

    (
        linear_acceleration,
        -angular_momentum / inertia,
        angular_acceleration,
    )
}
```

### Use actual thrust direction and magnitude in guidance scoring

```rust
fn estimate_remaining(
    world: &World,
    blueprint: &ShipBlueprint,
    target: [f64; 2],
    ship_radius: f64,
) -> f64 {
    let state = ship_state(world, blueprint);
    let snapshot = particles(world);
    let ship = &snapshot[..blueprint.parts.len()];
    let count = ship.len() as f64;
    let velocity = ship.iter().fold([0.0; 2], |mut sum, particle| {
        sum[0] += f64::from(particle.p.x - particle.pp.x) / count;
        sum[1] += f64::from(particle.p.y - particle.pp.y) / count;
        sum
    });
    let nearest_delta = [
        maths::torus_delta(target[0] - state.center[0]),
        maths::torus_delta(target[1] - state.center[1]),
    ];

    if nearest_delta[0].hypot(nearest_delta[1]) < 1.0e-9 {
        return 0.0;
    }

    // Guidance estimates only; candidate rollouts use Starlight unchanged.
    let (linear_acceleration, angular_velocity, angular_acceleration) =
        motion_estimate(world, blueprint, state.center, velocity);
    let acceleration =
        linear_acceleration[0].hypot(linear_acceleration[1]);
    let thrust_heading = if acceleration > 1.0e-12 {
        linear_acceleration[0].atan2(linear_acceleration[1])
    } else {
        state.heading
    };
    let acceleration = acceleration.max(1.0e-9);
    let mut best = (f64::INFINITY, 0.0_f64);

    // A longer wrapped approach can be faster than reversing momentum.
    for x_offset in [-1.0, 0.0, 1.0] {
        for y_offset in [-1.0, 0.0, 1.0] {
            let delta = [
                nearest_delta[0] + x_offset,
                nearest_delta[1] + y_offset,
            ];
            let distance = delta[0].hypot(delta[1]);
            let closing_speed =
                (velocity[0] * delta[0] + velocity[1] * delta[1])
                    / distance;
            let lateral_speed =
                (velocity[0] * delta[1] - velocity[1] * delta[0])
                    / distance;
            let remaining =
                (distance - SHIP_PARTICLE_DIAMETER * 0.5).max(0.0);
            let travel_time = (
                (closing_speed * closing_speed
                    + 2.0 * acceleration * remaining)
                    .sqrt()
                    - closing_speed
            ) / acceleration;

            let aim = [
                delta[0] - velocity[0] * travel_time,
                delta[1] - velocity[1] * travel_time,
            ];
            let aim_heading = if aim[0].hypot(aim[1]) > 1.0e-9 {
                aim[0].atan2(aim[1])
            } else {
                delta[0].atan2(delta[1])
            };
            let heading_error =
                (aim_heading - thrust_heading + PI).rem_euclid(TAU) - PI;
            let turn_cost = estimate_turn_time(
                heading_error,
                angular_velocity,
                angular_acceleration,
            );
            let score = travel_time
                + 0.35 * lateral_speed.abs() / acceleration
                + turn_cost;

            if score < best.0 {
                best = (score, travel_time);
            }
        }
    }

    let speed_squared =
        velocity[0] * velocity[0] + velocity[1] * velocity[1];
    let clearance_horizon = best.1.min(64.0);
    let clearance_cost = snapshot
        .iter()
        .filter(|particle| particle.kind == Kind::Asteroid)
        .map(|particle| {
            let offset = [
                maths::torus_delta(
                    f64::from(particle.p.x) - state.center[0],
                ),
                maths::torus_delta(
                    f64::from(particle.p.y) - state.center[1],
                ),
            ];
            let approach_time = if speed_squared > 1.0e-12 {
                ((offset[0] * velocity[0] + offset[1] * velocity[1])
                    / speed_squared)
                    .clamp(0.0, clearance_horizon)
            } else {
                0.0
            };
            let clearance = (
                offset[0] - velocity[0] * approach_time
            )
                .hypot(offset[1] - velocity[1] * approach_time)
                - ship_radius
                - f64::from(particle.diameter) * 0.5;

            (0.005 - clearance).max(0.0) * 1000.0
        })
        .fold(0.0_f64, f64::max);

    best.0 + clearance_cost
}
```

## file://./../../../../gravitle/autopilot/src/pilot_05_gpt/memory.md

### Record the corrected guidance model

```markdown
# Pilot #05

- Command selection uses receding-horizon beam search:
  three four-step segments, retaining two branches between segments.
- Every rollout uses the unchanged Starlight engine through `copy_world`.
- Searches prioritize the earliest predicted target collision; otherwise,
  they rank branches by elapsed time, cumulative asteroid-contact penalties,
  and estimated remaining travel time.
- Guidance derives both-booster translational acceleration and angular
  acceleration from runtime booster/link geometry.
- Turning costs compare the desired acceleration direction with actual
  thrust direction, not the headlight-based ship heading.
- Only the first command segment is executed before replanning.
  Existing target-change cache invalidation remains unchanged.
- Each search performs at most 80 physics steps, excluding copying and scoring.
- Construction performs no navigation planning; search runs inside `command`.
- No tests were added. Lint, timing, and evaluation were not run.
  Supplied reports do not validate these changes.
```

# Status

REVIEW