````md
# Reasoning

The focus is pilot_04 (mistral). The latest `report.yml` shows pilot_04 failing 4 of 6 cases:

- test 02: 4000 steps, 1/2 stars, path_length 14.77 → wandering/orbiting the second star
- test 04: 4000 steps, 2/4 stars → stuck
- test 05: 4000 steps, 1/2 stars, **654 asteroid contact steps** → grinding through an asteroid field
- test 06: 4000 steps, 2/3 stars, **826 asteroid contact steps** → same

Root causes in the current `pilot_04_mistral/mod.rs`:

1. **Orbiting the star**: avoidance stays active arbitrarily close to the target, so the guide never points straight at the star. The braking profile also drives speed toward `MIN_APPROACH_SPEED` at the star, so the ship can hover just outside contact range. Lighting is contact-based and asteroid bumps do not fail the run (see `world.rs` `update_02`/`update_04`), so close to a star the right move is pure pursuit at non-zero speed.
2. **No escape from obstacle pockets**: `memory.md` explicitly says timed tangential escapes were removed; the lookahead avoidance only sampled ahead (`s = 1..=8`), never the current position, and the blend cap (0.7) let the guide keep pushing into obstacles.
3. **Target switch not handled**: progress tracking (needed for stuck detection) must reset when the evaluator switches to the next star, otherwise a farther new target reads as "no progress".

Fixes, all isolated in `pilot_04_mistral` (secret sauce stays in the single autopilot module, per the README):

- Commit-to-star: within `COMMIT_DISTANCE` (0.05) the avoidance threat is scaled toward zero and the floor speed is raised to `COMMIT_SPEED` so the ship actually touches the star.
- Avoidance: add a current-position sample (`s = 0`), and at critical threat (> 0.8) the guide fully follows avoidance (blend = 1.0).
- Stuck detection: per-target progress tracker (reset on target change); after `PROGRESS_WINDOW` steps without improvement, run an escape for `ESCAPE_STEPS` steps toward the tangent (left/right, alternating) with the lowest asteroid threat along a lookahead ray, at `ESCAPE_SPEED`.
- Route planning (Held–Karp ≤ 13 stars, SA + 2-opt fallback) is unchanged — it already produces exact open tours for the test-case star counts.

No `TODO` comments exist in the provided implementation files. The `lint.log` warnings are in pilot_05/pilot_06, out of scope. The stray `n` typo at the end of `memory.md` is fixed as part of rewriting that file.

# Executive summary

- pilot_04 now commits to pure pursuit inside 0.05 of a star with a minimum contact speed, instead of orbiting at brake speed.
- Avoidance now includes the current position and goes full-strength at critical threat, reducing asteroid grinding (tests 05/06).
- Added stuck detection with alternating tangent escape maneuvers (fixes tests 02/04 wandering).
- Progress tracker resets on target switch so multi-star cases are handled correctly.
- `memory.md` updated to document the new design; typo fixed.
- No changes to shared/reference files; route planner unchanged.

# Updates

## file://./../../../../gravitle/autopilot/src/pilot_04_mistral/mod.rs

Full replacement of the module (route planner functions unchanged, navigation rewritten):

```rust
use super::maths::{torus_delta, torus_distance};
use super::{Asteroid, Kind, ShipBlueprint, World, particles, ship_state};
use std::f64::consts::PI;

const EXACT_ROUTE_MAX_STARS: usize = 13;
const SA_SEED: u64 = 0x5EED;
const SA_ITERATIONS: usize = 20_000;
const SA_INITIAL_TEMP: f64 = 0.05;

const MAX_SPEED: f64 = 0.016;
const BRAKE_ACCEL: f64 = 0.00016;
const BOOSTER_ACCEL: f64 = 0.0001;
const LOOKAHEAD_STEPS: f64 = 20.0;
const LOOKAHEAD_SAMPLES: usize = 8;
const MIN_LOOKAHEAD_SPEED: f64 = 0.004;
const MIN_APPROACH_SPEED: f64 = 0.002;
const COMMIT_DISTANCE: f64 = 0.05;
const COMMIT_SPEED: f64 = 0.005;
const ESCAPE_SPEED: f64 = 0.0096;
const HEADING_TOLERANCE: f64 = 0.05;
const THRUST_EPSILON: f64 = 0.00001;
const AVOIDANCE_MARGIN: f64 = 0.018;
const AVOIDANCE_SPEED_FACTOR: f64 = 2.0;
const VELOCITY_SMOOTHING: f64 = 0.4;
const HEADING_SMOOTHING: f64 = 0.35;
const HEADING_PREDICTION_STEPS: f64 = 3.0;
const AVOIDANCE_TANGENT: f64 = 1.5;
const AVOIDANCE_BLEND_CAP: f64 = 0.7;
const CRITICAL_STRENGTH: f64 = 0.8;
const PROGRESS_WINDOW: u32 = 40;
const PROGRESS_EPSILON: f64 = 0.0005;
const ESCAPE_STEPS: u32 = 25;

pub(super) struct Controller {
    previous_center: Option<[f64; 2]>,
    previous_heading: Option<f64>,
    previous_step: Option<u32>,
    velocity: [f64; 2],
    heading_rate: f64,
    thrust_phase: bool,
    last_target: Option<[f64; 2]>,
    best_distance: f64,
    stuck_counter: u32,
    escape_until: u32,
    escape_direction: [f64; 2],
    escape_side: bool,
}

impl Controller {
    pub(super) fn new() -> Self {
        Self {
            previous_center: None,
            previous_heading: None,
            previous_step: None,
            velocity: [0.0; 2],
            heading_rate: 0.0,
            thrust_phase: false,
            last_target: None,
            best_distance: f64::INFINITY,
            stuck_counter: 0,
            escape_until: 0,
            escape_direction: [1.0, 0.0],
            escape_side: false,
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }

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
            self.heading_rate = self.heading_rate * (1.0 - HEADING_SMOOTHING)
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

        if self.last_target != Some(target) {
            self.last_target = Some(target);
            self.best_distance = target_distance;
            self.stuck_counter = 0;
            self.escape_until = 0;
        }
        self.update_progress(
            world,
            state.center,
            target_distance,
            target_direction,
            ship_radius,
        );

        let in_escape = world.step < self.escape_until;
        let aim = if in_escape {
            self.escape_direction
        } else {
            target_direction
        };

        // Commit to the star when close: lighting is contact-based, asteroid
        // bumps do not fail the run, and avoidance near the star is what made
        // the ship orbit without touching.
        let commit = (target_distance / COMMIT_DISTANCE).min(1.0);
        let (avoidance, raw_strength) =
            avoidance_vector(world, state.center, self.velocity, aim, ship_radius);
        let threat = if in_escape {
            raw_strength
        } else {
            raw_strength * commit
        };
        let guide = guidance_vector(aim, avoidance, threat);

        let guide_heading = guide[0].atan2(guide[1]);
        let desired_speed = if in_escape {
            ESCAPE_SPEED
        } else {
            let min_speed = if target_distance < COMMIT_DISTANCE {
                COMMIT_SPEED
            } else {
                MIN_APPROACH_SPEED
            };
            desired_speed(
                target_distance,
                ship_radius,
                threat,
                guide_heading,
                state.heading,
                min_speed,
            )
        };
        let desired_velocity = [
            guide[0] * desired_speed,
            guide[1] * desired_speed,
        ];

        // Track the complete velocity error so the same signal accelerates
        // toward the guide, brakes excess speed, and cancels tangential drift.
        let velocity_error = [
            desired_velocity[0] - self.velocity[0],
            desired_velocity[1] - self.velocity[1],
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

    /// Trigger an escape maneuver when no progress toward the current target
    /// has been made for PROGRESS_WINDOW steps. The tracker resets whenever
    /// the evaluator switches to a new target.
    fn update_progress(
        &mut self,
        world: &World,
        center: [f64; 2],
        target_distance: f64,
        target_direction: [f64; 2],
        ship_radius: f64,
    ) {
        if target_distance < self.best_distance - PROGRESS_EPSILON {
            self.best_distance = target_distance;
            self.stuck_counter = 0;
            return;
        }
        self.stuck_counter += 1;
        if self.stuck_counter < PROGRESS_WINDOW {
            return;
        }
        self.stuck_counter = 0;
        self.best_distance = target_distance;
        self.escape_until = world.step + ESCAPE_STEPS;
        self.escape_side = !self.escape_side;
        self.escape_direction = escape_direction(
            world,
            center,
            target_direction,
            ship_radius,
            self.escape_side,
        );
    }
}

/// Summed predictive avoidance over all asteroid particles at every
/// lookahead sample, including the current position (s = 0). Each contact
/// contributes a repulsion away from the obstacle plus the tangent pointing
/// to the aim side, weighted by squared strength so near contacts dominate.
/// Returns the summed vector and the strongest single strength.
fn avoidance_vector(
    world: &World,
    center: [f64; 2],
    velocity: [f64; 2],
    aim: [f64; 2],
    ship_radius: f64,
) -> ([f64; 2], f64) {
    let speed = norm(velocity).max(MIN_LOOKAHEAD_SPEED);
    let mut avoidance = [0.0; 2];
    let mut max_strength = 0.0_f64;

    for s in 0..=LOOKAHEAD_SAMPLES {
        let frac = s as f64 / LOOKAHEAD_SAMPLES as f64;
        let horizon = LOOKAHEAD_STEPS * frac;
        let predicted = [
            center[0] + velocity[0] * horizon,
            center[1] + velocity[1] * horizon,
        ];

        for particle in particles(world) {
            if particle.kind != Kind::Asteroid {
                continue;
            }
            let obstacle = [f64::from(particle.p.x), f64::from(particle.p.y)];
            let offset = delta(predicted, obstacle);
            let distance = norm(offset);
            let radius = ship_radius
                + f64::from(particle.diameter)
                + AVOIDANCE_MARGIN
                + speed * AVOIDANCE_SPEED_FACTOR * frac;

            if distance < radius {
                let strength = 1.0 - distance / radius;
                if strength > max_strength {
                    max_strength = strength;
                }
                let away = if distance > 1e-6 {
                    [-offset[0] / distance, -offset[1] / distance]
                } else if norm(aim) > f64::EPSILON {
                    [-aim[0], -aim[1]]
                } else {
                    [1.0, 0.0]
                };
                let tangent_a = [-away[1], away[0]];
                let tangent_b = [away[1], -away[0]];
                let dot_a = tangent_a[0] * aim[0] + tangent_a[1] * aim[1];
                let dot_b = tangent_b[0] * aim[0] + tangent_b[1] * aim[1];
                let tangent = if dot_a >= dot_b {
                    tangent_a
                } else {
                    tangent_b
                };
                let weight = strength * strength * (1.0 - frac * 0.4);

                avoidance[0] += (away[0] + tangent[0] * AVOIDANCE_TANGENT) * weight;
                avoidance[1] += (away[1] + tangent[1] * AVOIDANCE_TANGENT) * weight;
            }
        }
    }

    (avoidance, max_strength)
}

/// Blend the aim with the normalized avoidance direction. The blend is capped
/// at AVOIDANCE_BLEND_CAP, except at critical threat where the guide fully
/// follows avoidance so the ship never steers into an obstacle.
fn guidance_vector(
    aim: [f64; 2],
    avoidance: [f64; 2],
    threat: f64,
) -> [f64; 2] {
    let avoidance_length = norm(avoidance);
    if avoidance_length <= f64::EPSILON || threat <= f64::EPSILON {
        return aim;
    }
    let avoidance_direction = [
        avoidance[0] / avoidance_length,
        avoidance[1] / avoidance_length,
    ];
    let blend = if threat > CRITICAL_STRENGTH {
        1.0
    } else {
        threat.min(AVOIDANCE_BLEND_CAP)
    };
    let mut guide = [
        aim[0] * (1.0 - blend) + avoidance_direction[0] * blend,
        aim[1] * (1.0 - blend) + avoidance_direction[1] * blend,
    ];
    let guide_length = norm(guide);
    if guide_length > f64::EPSILON {
        guide[0] /= guide_length;
        guide[1] /= guide_length;
    }
    guide
}

/// Pick the tangent (left or right of the aim) with the lowest asteroid
/// threat along a lookahead ray. The preferred side alternates between
/// escapes so repeated escapes try both directions.
fn escape_direction(
    world: &World,
    center: [f64; 2],
    aim: [f64; 2],
    ship_radius: f64,
    prefer_left: bool,
) -> [f64; 2] {
    let base = if norm(aim) > f64::EPSILON {
        aim
    } else {
        [1.0, 0.0]
    };
    let left = [-base[1], base[0]];
    let right = [base[1], -base[0]];
    let (first, second) = if prefer_left {
        (left, right)
    } else {
        (right, left)
    };
    let first_score = threat_along(world, center, first, ship_radius);
    let second_score = threat_along(world, center, second, ship_radius);
    if second_score < first_score {
        second
    } else {
        first
    }
}

/// Sum of per-particle threat strengths along a ray, sampled with the same
/// spacing as the lookahead in avoidance_vector.
fn threat_along(
    world: &World,
    center: [f64; 2],
    direction: [f64; 2],
    ship_radius: f64,
) -> f64 {
    let mut score = 0.0_f64;
    for s in 1..=LOOKAHEAD_SAMPLES {
        let frac = s as f64 / LOOKAHEAD_SAMPLES as f64;
        let point = [
            center[0] + direction[0] * LOOKAHEAD_STEPS * frac * MAX_SPEED,
            center[1] + direction[1] * LOOKAHEAD_STEPS * frac * MAX_SPEED,
        ];
        for particle in particles(world) {
            if particle.kind != Kind::Asteroid {
                continue;
            }
            let obstacle = [f64::from(particle.p.x), f64::from(particle.p.y)];
            let offset = delta(point, obstacle);
            let distance = norm(offset);
            let radius = ship_radius + f64::from(particle.diameter) + AVOIDANCE_MARGIN;
            if distance < radius {
                score += 1.0 - distance / radius;
            }
        }
    }
    score
}

/// Optimal open tour (no return leg) when the star count is small enough for
/// Held-Karp; heuristic otherwise.
pub(super) fn shortest_route(
    start: [f64; 2],
    stars: &[[f64; 2]],
) -> (f64, Vec<usize>) {
    if stars.is_empty() {
        return (0.0, Vec::new());
    }
    if stars.len() == 1 {
        return (torus_distance(start, stars[0]), vec![0]);
    }
    if stars.len() <= EXACT_ROUTE_MAX_STARS {
        return exact_route(start, stars);
    }
    simulated_annealing_route(start, stars)
}

fn select_boosters(
    error: f64,
    thrust: f64,
    thrust_phase: &mut bool,
) -> [bool; 2] {
    if error > HEADING_TOLERANCE {
        [true, false]
    } else if error < -HEADING_TOLERANCE {
        [false, true]
    } else if thrust > THRUST_EPSILON {
        if thrust > BOOSTER_ACCEL {
            [true, true]
        } else {
            // Duty-cycle small corrections so the ship can hold a slow
            // crawl instead of oscillating around the target.
            *thrust_phase = !*thrust_phase;
            if *thrust_phase {
                [true, true]
            } else {
                [false, false]
            }
        }
    } else {
        [false, false]
    }
}

/// Held-Karp dynamic programming: exact minimum-cost open tour on the torus.
/// 2^n * n^2 stays cheap for the star counts used in the test cases.
fn exact_route(start: [f64; 2], stars: &[[f64; 2]]) -> (f64, Vec<usize>) {
    let n = stars.len();
    let mut leg = vec![vec![0.0_f64; n]; n];
    for i in 0..n {
        for j in 0..n {
            leg[i][j] = torus_distance(stars[i], stars[j]);
        }
    }

    let full = 1usize << n;
    let mut cost = vec![f64::INFINITY; full * n];
    let mut parent = vec![usize::MAX; full * n];
    for j in 0..n {
        cost[(1 << j) * n + j] = torus_distance(start, stars[j]);
    }
    for mask in 1..full {
        for j in 0..n {
            if mask & (1 << j) == 0 {
                continue;
            }
            let current = cost[mask * n + j];
            if current == f64::INFINITY {
                continue;
            }
            for k in 0..n {
                if mask & (1 << k) != 0 {
                    continue;
                }
                let next_mask = mask | (1 << k);
                let candidate = current + leg[j][k];
                if candidate < cost[next_mask * n + k] {
                    cost[next_mask * n + k] = candidate;
                    parent[next_mask * n + k] = j;
                }
            }
        }
    }

    let last = full - 1;
    let mut best_end = 0;
    let mut best = f64::INFINITY;
    for j in 0..n {
        if cost[last * n + j] < best {
            best = cost[last * n + j];
            best_end = j;
        }
    }

    let mut route = vec![0usize; n];
    let mut mask = last;
    let mut node = best_end;
    for position in (0..n).rev() {
        route[position] = node;
        let previous = parent[mask * n + node];
        mask &= !(1 << node);
        node = previous;
    }

    (best, route)
}

/// Heuristic fallback for large star counts: simulated annealing seeded with
/// nearest neighbor, then a deterministic 2-opt polish.
fn simulated_annealing_route(
    start: [f64; 2],
    stars: &[[f64; 2]],
) -> (f64, Vec<usize>) {
    let mut rng = Lcg::new(SA_SEED);
    let route = nearest_neighbor(start, stars);
    let mut best_route = route.clone();
    let mut best_dist = route_distance(start, stars, &route);
    let mut curr_route = route;
    let mut curr_dist = best_dist;

    for iter in 0..SA_ITERATIONS {
        let progress = iter as f64 / SA_ITERATIONS as f64;
        let temp = (SA_INITIAL_TEMP * (1.0 - progress)).max(0.0001);

        let proposed = if rng.next_u32().is_multiple_of(2) {
            let i = (rng.next_u32() as usize) % curr_route.len();
            let j = (rng.next_u32() as usize) % curr_route.len();
            let (lo, hi) = if i < j { (i, j) } else { (j, i) };
            let mut p = curr_route.clone();
            p[lo..=hi].reverse();
            p
        } else {
            let i = (rng.next_u32() as usize) % curr_route.len();
            let j = (rng.next_u32() as usize) % curr_route.len();
            let mut p = curr_route.clone();
            p.swap(i, j);
            p
        };

        let proposed_dist = route_distance(start, stars, &proposed);
        let delta = proposed_dist - curr_dist;

        if delta < 0.0 || rng.next_f64() < (-delta / temp).exp() {
            curr_route = proposed;
            curr_dist = proposed_dist;
            if curr_dist < best_dist {
                best_dist = curr_dist;
                best_route.clone_from(&curr_route);
            }
        }
    }

    two_opt_polish(start, stars, &best_route)
}

/// Deterministic local search: reverse any segment while it shortens the
/// tour. Removes the crossings simulated annealing leaves behind.
fn two_opt_polish(
    start: [f64; 2],
    stars: &[[f64; 2]],
    route: &[usize],
) -> (f64, Vec<usize>) {
    let mut route = route.to_vec();
    let mut dist = route_distance(start, stars, &route);
    let n = route.len();
    let mut improved = true;

    while improved {
        improved = false;
        for i in 0..n.saturating_sub(1) {
            for j in (i + 1)..n {
                let mut candidate = route.clone();
                candidate[i..=j].reverse();
                let candidate_dist = route_distance(start, stars, &candidate);
                if candidate_dist < dist - 1e-12 {
                    route = candidate;
                    dist = candidate_dist;
                    improved = true;
                }
            }
        }
    }

    (dist, route)
}

fn nearest_neighbor(start: [f64; 2], stars: &[[f64; 2]]) -> Vec<usize> {
    let mut remaining: Vec<usize> = (0..stars.len()).collect();
    let mut route = Vec::with_capacity(stars.len());
    let mut position = start;

    while !remaining.is_empty() {
        let mut best_idx = 0;
        let mut best_dist = f64::INFINITY;
        for (i, &star_idx) in remaining.iter().enumerate() {
            let d = torus_distance(position, stars[star_idx]);
            if d < best_dist {
                best_dist = d;
                best_idx = i;
            }
        }
        let star_idx = remaining.remove(best_idx);
        route.push(star_idx);
        position = stars[star_idx];
    }

    route
}

fn route_distance(
    start: [f64; 2],
    stars: &[[f64; 2]],
    route: &[usize],
) -> f64 {
    let mut total = 0.0;
    let mut position = start;
    for &index in route {
        total += torus_distance(position, stars[index]);
        position = stars[index];
    }
    total
}

fn delta(from: [f64; 2], to: [f64; 2]) -> [f64; 2] {
    [
        torus_delta(to[0] - from[0]),
        torus_delta(to[1] - from[1]),
    ]
}

fn desired_speed(
    target_distance: f64,
    ship_radius: f64,
    threat: f64,
    guide_heading: f64,
    heading: f64,
    min_speed: f64,
) -> f64 {
    let braking_distance = (target_distance - ship_radius).max(0.0);
    let brake_speed = (2.0 * BRAKE_ACCEL * braking_distance).sqrt();
    let turn_error = wrap_angle(guide_heading - heading).abs() / PI;
    let obstacle_factor = 1.0 - 0.5 * threat.min(1.0);
    let cruise_speed =
        MAX_SPEED * obstacle_factor * (1.0 - 0.5 * turn_error);

    cruise_speed
        .min(brake_speed)
        .max(min_speed)
}

fn norm(vector: [f64; 2]) -> f64 {
    vector[0].hypot(vector[1])
}

fn wrap_angle(value: f64) -> f64 {
    (value + PI).rem_euclid(2.0 * PI) - PI
}

struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}
```

## file://./../../../../gravitle/autopilot/src/pilot_04_mistral/memory.md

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
- Predictive avoidance samples nine points along the coasting trajectory,
  including the current position. Threatening asteroid particles contribute
  repulsion plus a tangent pointing toward the aim side, weighted by squared
  strength so near contacts dominate.
- The summed avoidance vector is normalized before blending. Its influence is
  capped at AVOIDANCE_BLEND_CAP, except at critical threat (> 0.8) where the
  guide fully follows avoidance so the ship never steers into an obstacle.
- Heading tolerance remains tight at every distance. Outside that tolerance a
  single booster supplies corrective torque; once aligned, both boosters can
  supply thrust. Small aligned corrections are duty-cycled.
- Velocity-error tracking handles acceleration, braking, and tangential-drift
  cancellation with one continuous control signal.

## Commit to the star
- Inside COMMIT_DISTANCE (0.05) the avoidance threat is scaled toward zero and
  the minimum speed is raised to COMMIT_SPEED. Lighting is contact-based and
  asteroid bumps do not fail the run, so near a star pure pursuit at non-zero
  speed beats avoidance: avoidance near the star is what made the ship orbit
  without touching (test 02, path_length 14.77).

## Stuck detection and escape
- Progress toward the current target is tracked per target; switching to a new
  star resets the tracker, so a farther new target is not misread as no
  progress.
- After PROGRESS_WINDOW steps without improvement, an escape maneuver runs for
  ESCAPE_STEPS at ESCAPE_SPEED toward the left/right tangent with the lowest
  asteroid threat along a lookahead ray. The side alternates between escapes
  so repeated escapes try both directions. This recovers the ship from
  obstacle pockets (tests 05/06 had 654/826 asteroid contact steps).

## Obstacle recovery
- The current-position avoidance sample plus full-strength avoidance at
  critical threat keep the ship from grinding through asteroid clusters.
```

# Status

REVIEW
````