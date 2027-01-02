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
const SPEED_TOLERANCE: f64 = 0.00025;
const MIN_APPROACH_SPEED: f64 = 0.002;
const HEADING_TOLERANCE: f64 = 0.05;
const THRUST_EPSILON: f64 = 0.00001;
const AVOIDANCE_MARGIN: f64 = 0.018;
const AVOIDANCE_SPEED_FACTOR: f64 = 2.0;
const VELOCITY_SMOOTHING: f64 = 0.4;
const HEADING_SMOOTHING: f64 = 0.35;
const HEADING_PREDICTION_STEPS: f64 = 3.0;
const AVOIDANCE_TANGENT: f64 = 1.5;
const AVOIDANCE_BLEND_CAP: f64 = 0.7;

pub(super) struct Controller {
    previous_center: Option<[f64; 2]>,
    previous_heading: Option<f64>,
    previous_step: Option<u32>,
    velocity: [f64; 2],
    heading_rate: f64,
    thrust_phase: bool,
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
}

/// Summed predictive avoidance over all asteroid particles at every
/// lookahead sample. Each contact contributes a repulsion away from the
/// obstacle plus the tangent pointing to the target side, weighted by
/// squared strength so near contacts dominate. Returns the summed vector
/// and the strongest single strength (used to slow down and cap the blend).
fn avoidance_vector(
    world: &World,
    center: [f64; 2],
    velocity: [f64; 2],
    target_direction: [f64; 2],
    ship_radius: f64,
) -> ([f64; 2], f64) {
    let speed = norm(velocity).max(MIN_LOOKAHEAD_SPEED);
    let mut avoidance = [0.0; 2];
    let mut max_strength = 0.0_f64;

    for s in 1..=LOOKAHEAD_SAMPLES {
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
                } else if norm(target_direction) > f64::EPSILON {
                    [-target_direction[0], -target_direction[1]]
                } else {
                    [1.0, 0.0]
                };
                let tangent_a = [-away[1], away[0]];
                let tangent_b = [away[1], -away[0]];
                let dot_a = tangent_a[0] * target_direction[0]
                    + tangent_a[1] * target_direction[1];
                let dot_b = tangent_b[0] * target_direction[0]
                    + tangent_b[1] * target_direction[1];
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

fn guidance_vector(
    target_direction: [f64; 2],
    avoidance: [f64; 2],
    max_strength: f64,
) -> [f64; 2] {
    let avoidance_length = norm(avoidance);
    let avoidance_direction = if avoidance_length > f64::EPSILON {
        [
            avoidance[0] / avoidance_length,
            avoidance[1] / avoidance_length,
        ]
    } else {
        [0.0; 2]
    };
    let blend = max_strength.min(AVOIDANCE_BLEND_CAP);
    let mut guide = [
        target_direction[0] * (1.0 - blend)
            + avoidance_direction[0] * blend,
        target_direction[1] * (1.0 - blend)
            + avoidance_direction[1] * blend,
    ];
    let guide_length = norm(guide);
    if guide_length > f64::EPSILON {
        guide[0] /= guide_length;
        guide[1] /= guide_length;
    }
    guide
}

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