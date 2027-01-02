use super::maths::{torus_delta, torus_distance};
use super::{Asteroid, Kind, ShipBlueprint, World, particles, ship_state};
use std::f64::consts::PI;

const MAX_SPEED: f64 = 0.014;
const MIN_SPEED: f64 = 0.002;
const BRAKE_ACCEL: f64 = 0.00025;
const BOOSTER_ACCEL: f64 = 0.0001;
const LOOKAHEAD_STEPS: f64 = 25.0;
const LOOKAHEAD_SAMPLES: usize = 6;
const HEADING_TOLERANCE: f64 = 0.05;
const CRUISE_TOLERANCE: f64 = 0.45;
const CRUISE_DISTANCE: f64 = 0.25;
const THRUST_EPSILON: f64 = 0.00001;
const AVOIDANCE_MARGIN: f64 = 0.03;
const VELOCITY_SMOOTHING: f64 = 0.4;
const SA_ITERATIONS: usize = 5_000;
const SA_INITIAL_TEMP: f64 = 0.02;
const SA_SEED: u64 = 0x5EED_0404_5EED_0404;
const EXACT_ROUTE_MAX_STARS: usize = 13;

pub(super) struct Controller {
    previous_center: Option<[f64; 2]>,
    velocity: [f64; 2],
    thrust_phase: bool,
}

impl Controller {
    pub(super) fn new() -> Self {
        Self {
            previous_center: None,
            velocity: [0.0; 2],
            thrust_phase: false,
        }
    }

    pub(super) fn reset(&mut self) {
        self.previous_center = None;
        self.velocity = [0.0; 2];
        self.thrust_phase = false;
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

        if let Some(previous) = self.previous_center {
            let measured = delta(previous, state.center);
            self.velocity = [
                self.velocity[0] * (1.0 - VELOCITY_SMOOTHING)
                    + measured[0] * VELOCITY_SMOOTHING,
                self.velocity[1] * (1.0 - VELOCITY_SMOOTHING)
                    + measured[1] * VELOCITY_SMOOTHING,
            ];
        }
        self.previous_center = Some(state.center);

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

        let (avoidance, max_strength) =
            avoidance_vector(world, state.center, self.velocity, ship_radius);
        let guide = guidance_vector(target_direction, avoidance, max_strength);

        let desired = desired_speed(
            target_distance,
            max_strength,
            guide[0].atan2(guide[1]),
            state.heading,
        );
        let desired_velocity = [guide[0] * desired, guide[1] * desired];
        let acceleration = [
            desired_velocity[0] - self.velocity[0],
            desired_velocity[1] - self.velocity[1],
        ];
        let acceleration_length = norm(acceleration);

        let steering = if acceleration_length > THRUST_EPSILON {
            acceleration
        } else {
            guide
        };
        let desired_heading = if norm(steering) > f64::EPSILON {
            steering[0].atan2(steering[1])
        } else {
            state.heading
        };
        let error = wrap_angle(desired_heading - state.heading);

        // Far from the target, tolerate a wide heading error and keep both
        // boosters firing: pursuit guidance closes the error while the ship
        // accelerates, which is faster than turning in place. Close to the
        // target, tighten the tolerance for a precise arrival.
        let cruise = (target_distance / CRUISE_DISTANCE).clamp(0.0, 1.0);
        let tolerance =
            HEADING_TOLERANCE + (CRUISE_TOLERANCE - HEADING_TOLERANCE) * cruise;

        select_boosters(error, tolerance, acceleration_length, &mut self.thrust_phase)
    }
}

/// Predictive avoidance: sample points along the coasting trajectory; the
/// margin grows with speed so fast approaches react earlier.
fn avoidance_vector(
    world: &World,
    center: [f64; 2],
    velocity: [f64; 2],
    ship_radius: f64,
) -> ([f64; 2], f64) {
    let speed = norm(velocity);
    let mut avoidance = [0.0; 2];
    let mut max_strength = 0.0_f64;

    for s in 1..=LOOKAHEAD_SAMPLES {
        let frac = s as f64 / LOOKAHEAD_SAMPLES as f64;
        let predicted = [
            center[0] + velocity[0] * LOOKAHEAD_STEPS * frac,
            center[1] + velocity[1] * LOOKAHEAD_STEPS * frac,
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
                + speed * 3.0 * frac;

            if distance < radius {
                let t = distance / radius;
                let strength = (1.0 - t) * (1.0 - t);
                let weight = strength * (1.0 - frac * 0.5);
                if distance > 1e-6 {
                    avoidance[0] -= offset[0] / distance * weight;
                    avoidance[1] -= offset[1] / distance * weight;
                }
                max_strength = max_strength.max(strength);
            }
        }
    }

    (avoidance, max_strength)
}

/// Blend the target direction with the avoidance repulsion, then normalize.
fn guidance_vector(
    target_direction: [f64; 2],
    avoidance: [f64; 2],
    max_strength: f64,
) -> [f64; 2] {
    let blend = max_strength.min(0.8);
    let mut guide = [
        target_direction[0] * (1.0 - blend) + avoidance[0],
        target_direction[1] * (1.0 - blend) + avoidance[1],
    ];
    let guide_length = norm(guide);
    if guide_length > f64::EPSILON {
        guide[0] /= guide_length;
        guide[1] /= guide_length;
    }
    guide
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

/// Heading error beyond tolerance fires a single booster (turn while still
/// thrusting); when aligned and acceleration is needed, both boosters fire.
fn select_boosters(
    error: f64,
    tolerance: f64,
    acceleration_length: f64,
    thrust_phase: &mut bool,
) -> [bool; 2] {
    if error > tolerance {
        [true, false]
    } else if error < -tolerance {
        [false, true]
    } else if acceleration_length > THRUST_EPSILON {
        if acceleration_length > BOOSTER_ACCEL {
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

/// Cruise at `MAX_SPEED`, brake early enough to arrive on the target, slow down
/// while turning, crawl when boxed in.
fn desired_speed(
    target_distance: f64,
    max_strength: f64,
    guide_heading: f64,
    heading: f64,
) -> f64 {
    let clearance = 1.0 - max_strength.min(1.0);
    let brake_speed = (2.0 * BRAKE_ACCEL * target_distance).sqrt().max(MIN_SPEED);
    let turn_error = wrap_angle(guide_heading - heading).abs() / PI;
    MAX_SPEED.min(brake_speed) * clearance * (1.0 - 0.7 * turn_error)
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