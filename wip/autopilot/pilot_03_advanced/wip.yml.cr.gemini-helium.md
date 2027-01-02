# Reasoning

The current `file://./../../../../gravitle/autopilot/output/report.yml` contradicts the earlier review logs: pilot `03` now **fails** test case `06` (`success: false`, `4000` steps, `2/3` stars, `3071` asteroid contact steps, `148` aborted steps, `3356.3 ms` — nearly 2x slower than the other pilots).

Review of `file://./../../../../gravitle/autopilot/src/pilot_03_advanced/mod.rs` identifies four concrete defects causing the contact lock-in and step-budget aborts (no TODOs remain, and startup/isolation rules are already respected):

1. **Silent fallback to `target` in `navigation_target`**: When inflated `clearance` discs overlap or block a tight corridor (or contain the ship/star), no visibility-graph edge reaches `target` and `navigation_target` falls back to returning `target` straight into the asteroid cluster. Adding tiered fallback clearances (`Full` -> `Tight` -> `Minimal`) and caching the tier used prevents driving blindly into asteroids while keeping full clearance whenever a safe path exists.
2. **Per-step cache and commitment thrashing during sustained contact**: In `Controller::command`, `if target_changed || contact` clears `committed_steps`, `cached_waypoint`, and `waypoint_age` on every consecutive collision step instead of only on collision entry. This defeats avoidance commitment (causing oscillation) and forces full A* rebuilds every step.
3. **Unpruned dominated rollouts in `simulate_rollout`**: Whenever `nominal_outcome.contacts > 0`, `choose_avoidance_action` runs 21 full 120-step rollouts even after a candidate already exceeds the best candidate's contact count (or ties it with an earlier `first_contact`). Because `contacts` is non-decreasing and `first_contact` is fixed once set, early exit is exact and cuts avoidance compute cost.
4. **Missing outward escape override**: Heading overrides in `choose_avoidance_action` only cover `±1.5 rad` around `nominal_heading`, so a ship pinned against an asteroid may never test thrusting directly outward from overlapping clearance discs.

# Executive summary

- Add tiered clearance fallback (`Full` -> `Tight` -> `Minimal`) to `navigation_target` and track `cached_clearance` in `Controller` so narrow gaps and overlapping discs no longer fall back straight into `target` or thrash staleness checks.
- Track `was_in_contact` in `Controller` so sustained asteroid contact only invalidates commitment and waypoint cache on collision entry (`contact && !self.was_in_contact`).
- Add exact early-exit pruning in `simulate_rollout` based on `(max_contacts, min_first_contact)` to eliminate wasted rollout work and reduce aborted steps.
- Add a single outward `escape_heading` override in `choose_avoidance_action` when inside any asteroid clearance disc.
- No tests added; no reference files modified.

# Updates


## file://./../../../../gravitle/autopilot/src/pilot_03_advanced/mod.rs


### Controller state and tiered clearance types
```rust
#[derive(Clone, Copy)]
enum ClearanceLevel {
    Full,
    Tight,
    Minimal,
}

pub(super) struct Controller {
    committed_action: [bool; 2],
    committed_steps: u32,
    last_target: Option<[f64; 2]>,
    cached_waypoint: Option<[f64; 2]>,
    cached_clearance: ClearanceLevel,
    waypoint_age: u32,
    was_in_contact: bool,
}
```


### Tiered clearance helpers and fallback visibility-graph routing
```rust
fn clearance_for(
    asteroid: &Asteroid,
    ship_radius: f64,
    level: ClearanceLevel,
) -> f64 {
    match level {
        ClearanceLevel::Full => {
            asteroid.diameter * 0.5
                + ship_radius
                + SHIP_PARTICLE_DIAMETER * 0.5
        }
        ClearanceLevel::Tight => asteroid.diameter * 0.5 + ship_radius,
        ClearanceLevel::Minimal => {
            asteroid.diameter * 0.5 + SHIP_PARTICLE_DIAMETER
        }
    }
}

fn clearance(asteroid: &Asteroid, ship_radius: f64) -> f64 {
    clearance_for(asteroid, ship_radius, ClearanceLevel::Full)
}

fn clear_segment_delta_with_level(
    start: [f64; 2],
    displacement: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
    level: ClearanceLevel,
) -> bool {
    let length_squared =
        displacement[0] * displacement[0] + displacement[1] * displacement[1];

    if length_squared <= f64::EPSILON {
        return true;
    }

    for asteroid in asteroids {
        let radius = clearance_for(asteroid, ship_radius, level);
        let radius_sq = radius * radius;
        let relative = [
            torus_delta(asteroid.position[0] - start[0]),
            torus_delta(asteroid.position[1] - start[1]),
        ];

        for offset_x in [-1.0, 0.0, 1.0] {
            for offset_y in [-1.0, 0.0, 1.0] {
                let center = [relative[0] + offset_x, relative[1] + offset_y];
                let projection =
                    center[0] * displacement[0] + center[1] * displacement[1];
                let fraction = (projection / length_squared).clamp(0.0, 1.0);
                let nearest = [
                    center[0] - fraction * displacement[0],
                    center[1] - fraction * displacement[1],
                ];
                let distance_squared =
                    nearest[0] * nearest[0] + nearest[1] * nearest[1];

                // Permit escape when already inside an inflated clearance disc.
                if distance_squared < radius_sq && projection > 0.0 {
                    return false;
                }
            }
        }
    }

    true
}

fn clear_segment_delta(
    start: [f64; 2],
    displacement: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> bool {
    clear_segment_delta_with_level(
        start,
        displacement,
        asteroids,
        ship_radius,
        ClearanceLevel::Full,
    )
}

fn clear_segment_with_level(
    start: [f64; 2],
    end: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
    level: ClearanceLevel,
) -> bool {
    clear_segment_delta_with_level(
        start,
        [
            torus_delta(end[0] - start[0]),
            torus_delta(end[1] - start[1]),
        ],
        asteroids,
        ship_radius,
        level,
    )
}

fn clear_segment(
    start: [f64; 2],
    end: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> bool {
    clear_segment_with_level(
        start,
        end,
        asteroids,
        ship_radius,
        ClearanceLevel::Full,
    )
}

fn find_waypoint(
    start: [f64; 2],
    target: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
    level: ClearanceLevel,
) -> Option<[f64; 2]> {
    if clear_segment_with_level(start, target, asteroids, ship_radius, level) {
        return Some(target);
    }

    let mut nodes = vec![start, target];
    let chord_padding = match level {
        ClearanceLevel::Full => SHIP_PARTICLE_DIAMETER * 0.5,
        ClearanceLevel::Tight | ClearanceLevel::Minimal => 0.0,
    };

    for asteroid in asteroids {
        // The additional radius keeps adjacent polygon chords outside clearance.
        let radius = clearance_for(asteroid, ship_radius, level)
            / (PI / 16.0).cos()
            + chord_padding;

        for index in 0..16 {
            let angle = TAU * f64::from(index) / 16.0;
            let node = [
                (asteroid.position[0] + radius * angle.cos()).rem_euclid(1.0),
                (asteroid.position[1] + radius * angle.sin()).rem_euclid(1.0),
            ];
            let inside_other = asteroids.iter().any(|other| {
                let other_clearance =
                    clearance_for(other, ship_radius, level);
                torus_distance_sq(node, other.position)
                    < other_clearance * other_clearance
            });

            if !inside_other {
                nodes.push(node);
            }
        }
    }

    // Direct torus distance cannot exceed the remaining graph-path distance.
    let estimates: Vec<f64> = nodes
        .iter()
        .map(|&node| torus_distance(node, target))
        .collect();
    let mut distances = vec![f64::INFINITY; nodes.len()];
    let mut parents = vec![None; nodes.len()];
    let mut visited = vec![false; nodes.len()];
    distances[0] = 0.0;

    for _ in 0..nodes.len() {
        let Some(current) = (0..nodes.len())
            .filter(|&index| !visited[index])
            .min_by(|&left, &right| {
                let left_cost = distances[left] + estimates[left];
                let right_cost = distances[right] + estimates[right];
                left_cost.total_cmp(&right_cost)
            })
        else {
            break;
        };

        if !distances[current].is_finite() || current == 1 {
            break;
        }

        visited[current] = true;

        for next in 0..nodes.len() {
            if visited[next] {
                continue;
            }

            let distance = distances[current]
                + torus_distance(nodes[current], nodes[next]);

            // Clearance checks are unnecessary unless this edge improves the path.
            if distance >= distances[next]
                || !clear_segment_with_level(
                    nodes[current],
                    nodes[next],
                    asteroids,
                    ship_radius,
                    level,
                )
            {
                continue;
            }

            distances[next] = distance;
            parents[next] = Some(current);
        }
    }

    let mut next = 1;
    while let Some(previous) = parents[next] {
        if previous == 0 {
            return Some(nodes[next]);
        }
        next = previous;
    }

    None
}

fn navigation_target(
    start: [f64; 2],
    target: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> ([f64; 2], ClearanceLevel) {
    for level in [
        ClearanceLevel::Full,
        ClearanceLevel::Tight,
        ClearanceLevel::Minimal,
    ] {
        if let Some(waypoint) =
            find_waypoint(start, target, asteroids, ship_radius, level)
        {
            return (waypoint, level);
        }
    }

    (target, ClearanceLevel::Minimal)
}
```


### Exact early-exit pruning in `simulate_rollout` and outward escape candidate in `choose_avoidance_action`
```rust
fn exceeds_contact_limit(
    contacts: u32,
    first_contact: u32,
    limit: Option<(u32, u32)>,
) -> bool {
    limit.is_some_and(|(max_contacts, min_first_contact)| {
        contacts > max_contacts
            || (contacts == max_contacts && first_contact < min_first_contact)
    })
}

fn simulate_rollout(
    ctx: &RolloutContext<'_>,
    override_plan: Option<(Override, u32)>,
    contact_limit: Option<(u32, u32)>,
) -> RolloutOutcome {
    let kin = ctx.kin;
    let ship_radius_sq = ctx.ship_radius * ctx.ship_radius;
    let mut state = RolloutState {
        pose: kin.pose,
        active_waypoint: ctx.waypoint,
        goal_disp: ctx.initial_disp,
        heading_to_target: ctx.heading_to_target,
        cached_desired: None,
        contacts: 0,
        first_contact: 0,
    };

    for step in 1..=ROLLOUT_HORIZON {
        if !state.heading_to_target
            && step % CLEAR_CHECK_INTERVAL == 0
            && clear_segment(
                state.pose.pos,
                ctx.target,
                ctx.asteroids,
                ctx.ship_radius,
            )
        {
            state.active_waypoint = ctx.target;
            state.goal_disp = [
                torus_delta(ctx.target[0] - state.pose.pos[0]),
                torus_delta(ctx.target[1] - state.pose.pos[1]),
            ];
            state.heading_to_target = true;
            state.cached_desired = None;
        }

        let action = if step == 1 && override_plan.is_none() {
            ctx.nominal_action
        } else {
            choose_rollout_action(&mut state, kin, override_plan, step)
        };
        state.pose = step_kinematics(state.pose, kin, action);
        state.goal_disp[0] -= state.pose.vel[0];
        state.goal_disp[1] -= state.pose.vel[1];
        record_asteroid_contacts(&mut state, ctx, step);

        if exceeds_contact_limit(
            state.contacts,
            state.first_contact,
            contact_limit,
        ) {
            return RolloutOutcome {
                contacts: state.contacts,
                first_contact: state.first_contact,
                hit: false,
                hit_step: ROLLOUT_HORIZON,
                est_total_steps: f64::INFINITY,
            };
        }

        if torus_distance_sq(state.pose.pos, ctx.target) <= ship_radius_sq {
            return RolloutOutcome {
                contacts: state.contacts,
                first_contact: state.first_contact,
                hit: true,
                hit_step: step,
                est_total_steps: f64::from(step),
            };
        }
    }

    let (_, remaining_wp) = intercept_for_displacement(
        state.pose,
        state.goal_disp,
        kin,
        ROLLOUT_BISECTION_STEPS,
    );
    let tail_distance = if state.heading_to_target {
        0.0
    } else {
        torus_distance(state.active_waypoint, ctx.target)
    };
    let tail_time = if tail_distance > 0.0 {
        (2.0 * tail_distance / kin.max_accel).sqrt()
    } else {
        0.0
    };

    RolloutOutcome {
        contacts: state.contacts,
        first_contact: state.first_contact,
        hit: false,
        hit_step: ROLLOUT_HORIZON,
        est_total_steps: f64::from(ROLLOUT_HORIZON) + remaining_wp + tail_time,
    }
}

fn escape_heading(
    pos: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> Option<f64> {
    let mut outward = [0.0; 2];

    for asteroid in asteroids {
        let radius = clearance(asteroid, ship_radius);
        let dx = torus_delta(pos[0] - asteroid.position[0]);
        let dy = torus_delta(pos[1] - asteroid.position[1]);
        let dist = dx.hypot(dy);

        if dist < radius && dist > 1e-9 {
            let depth = radius - dist;
            outward[0] += dx / dist * depth;
            outward[1] += dy / dist * depth;
        }
    }

    if outward[0].hypot(outward[1]) <= 1e-9 {
        None
    } else {
        Some(outward[0].atan2(outward[1]))
    }
}

fn choose_avoidance_action(
    ctx: &RolloutContext<'_>,
    nominal_heading: f64,
    nominal_action: [bool; 2],
    nominal_outcome: RolloutOutcome,
) -> [bool; 2] {
    let mut best_outcome = nominal_outcome;
    let mut best_action = nominal_action;

    for action in [
        [false, false],
        [true, false],
        [false, true],
        [true, true],
    ] {
        for hold in [10, 22, 36] {
            let outcome = simulate_rollout(
                ctx,
                Some((Override::Action(action), hold)),
                Some((best_outcome.contacts, best_outcome.first_contact)),
            );
            if is_better(&outcome, &best_outcome) {
                best_outcome = outcome;
                best_action = action;
            }
        }
    }

    for offset in [-1.5, -1.0, -0.55, 0.55, 1.0, 1.5] {
        let override_kind =
            Override::Heading(wrap_angle(nominal_heading + offset));
        let outcome = simulate_rollout(
            ctx,
            Some((override_kind, 30)),
            Some((best_outcome.contacts, best_outcome.first_contact)),
        );
        if is_better(&outcome, &best_outcome) {
            best_outcome = outcome;
            best_action = action_for_override(ctx.kin, override_kind);
        }
    }

    if let Some(escape) =
        escape_heading(ctx.kin.pose.pos, ctx.asteroids, ctx.ship_radius)
    {
        let override_kind = Override::Heading(escape);
        let outcome = simulate_rollout(
            ctx,
            Some((override_kind, 30)),
            Some((best_outcome.contacts, best_outcome.first_contact)),
        );
        if is_better(&outcome, &best_outcome) {
            best_outcome = outcome;
            best_action = action_for_override(ctx.kin, override_kind);
        }
    }

    if ctx.kin.pose.vel[0].hypot(ctx.kin.pose.vel[1]) > 1e-5 {
        let brake_action = action_for_override(ctx.kin, Override::Brake);
        for hold in [24, 48, 80] {
            let outcome = simulate_rollout(
                ctx,
                Some((Override::Brake, hold)),
                Some((best_outcome.contacts, best_outcome.first_contact)),
            );
            if is_better(&outcome, &best_outcome) {
                best_outcome = outcome;
                best_action = brake_action;
            }
        }
    }

    best_action
}
```


### `Controller` implementation using cached clearance level and collision-entry resets
```rust
impl Controller {
    pub(super) fn new() -> Self {
        Self {
            committed_action: [false; 2],
            committed_steps: 0,
            last_target: None,
            cached_waypoint: None,
            cached_clearance: ClearanceLevel::Full,
            waypoint_age: 0,
            was_in_contact: false,
        }
    }

    pub(super) fn reset(&mut self) {
        self.committed_action = [false; 2];
        self.committed_steps = 0;
        self.last_target = None;
        self.cached_waypoint = None;
        self.cached_clearance = ClearanceLevel::Full;
        self.waypoint_age = 0;
        self.was_in_contact = false;
    }

    fn update_waypoint(
        &mut self,
        center: [f64; 2],
        target: [f64; 2],
        asteroids: &[Asteroid],
        ship_radius: f64,
    ) -> ([f64; 2], bool) {
        if clear_segment(center, target, asteroids, ship_radius) {
            self.cached_waypoint = None;
            self.cached_clearance = ClearanceLevel::Full;
            self.waypoint_age = 0;
            return (target, true);
        }

        let stale = self.waypoint_age == 0
            || self.cached_waypoint.is_none_or(|cached| {
                let arrived = torus_distance_sq(center, cached)
                    <= ship_radius * ship_radius;
                arrived
                    || !clear_segment_with_level(
                        center,
                        cached,
                        asteroids,
                        ship_radius,
                        self.cached_clearance,
                    )
            });

        let next = if stale {
            let (computed, level) =
                navigation_target(center, target, asteroids, ship_radius);
            self.cached_waypoint = Some(computed);
            self.cached_clearance = level;
            self.waypoint_age = CLEAR_CHECK_INTERVAL;
            computed
        } else {
            self.cached_waypoint.unwrap_or(target)
        };

        self.waypoint_age = self.waypoint_age.saturating_sub(1);
        (next, false)
    }

    pub(super) fn command(
        &mut self,
        world: &World,
        blueprint: &ShipBlueprint,
        target: [f64; 2],
        asteroids: &[Asteroid],
        ship_radius: f64,
    ) -> [bool; 2] {
        let snapshot = particles(world);
        let target_exists = snapshot.iter().any(|particle| {
            particle.kind == Kind::Unlighted
                && torus_distance(
                    [f64::from(particle.p.x), f64::from(particle.p.y)],
                    target,
                ) < TARGET_TOLERANCE
        });

        if !target_exists {
            self.reset();
            return [false; 2];
        }

        let target_changed = self
            .last_target
            .is_none_or(|prev| torus_distance(prev, target) >= TARGET_TOLERANCE);
        let contact = snapshot.iter().any(|particle| {
            particle.kind == Kind::Asteroid
                && particle.collision_response_count > 0
        });

        if target_changed || (contact && !self.was_in_contact) {
            self.committed_steps = 0;
            self.last_target = Some(target);
            self.cached_waypoint = None;
            self.cached_clearance = ClearanceLevel::Full;
            self.waypoint_age = 0;
        }
        self.was_in_contact = contact;

        let kin = extract_kinematics(world, blueprint);
        let (waypoint, heading_to_target) =
            self.update_waypoint(kin.pose.pos, target, asteroids, ship_radius);
        let (best_disp, nominal_heading, est_time) = best_intercept(
            &kin,
            waypoint,
            heading_to_target,
            asteroids,
            ship_radius,
        );
        let init_dist_sq: Vec<f64> = asteroids
            .iter()
            .map(|asteroid| torus_distance_sq(kin.pose.pos, asteroid.position))
            .collect();

        let nominal_action = if heading_to_target
            && hits_target_with_both_boosters(
                &kin,
                best_disp,
                asteroids,
                ship_radius,
                &init_dist_sq,
                (est_time.ceil() as u32).min(MAX_DIRECT_BURN_STEPS),
            ) {
            [true, true]
        } else {
            attitude_action(
                wrap_angle(nominal_heading - kin.pose.heading),
                kin.pose.omega,
                &kin,
            )
        };

        if asteroids.is_empty() {
            self.committed_steps = 0;
            return nominal_action;
        }

        let ctx = RolloutContext {
            kin: &kin,
            nominal_action,
            target,
            waypoint,
            initial_disp: best_disp,
            heading_to_target,
            asteroids,
            ship_radius,
            init_dist_sq: &init_dist_sq,
        };
        let nominal_outcome = simulate_rollout(&ctx, None, None);

        if nominal_outcome.contacts == 0 {
            self.committed_steps = 0;
            return nominal_action;
        }

        if self.committed_steps > 0 {
            self.committed_steps -= 1;
            return self.committed_action;
        }

        let best_action = choose_avoidance_action(
            &ctx,
            nominal_heading,
            nominal_action,
            nominal_outcome,
        );
        self.committed_action = best_action;
        self.committed_steps = AVOID_COMMIT_STEPS;
        best_action
    }
}
```


# Status

REVIEW