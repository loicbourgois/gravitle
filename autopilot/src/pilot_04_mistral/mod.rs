use super::{Asteroid, Kind, ShipBlueprint, World, particles, ship_state};
use std::f64::consts::PI;

const MAX_SPEED: f64 = 0.006;
const LOOKAHEAD_STEPS: f64 = 20.0;
const HEADING_TOLERANCE: f64 = 0.05;
const THRUST_EPSILON: f64 = 0.00001;
const AVOIDANCE_MARGIN: f64 = 0.03;
const SA_ITERATIONS: usize = 5_000;
const SA_INITIAL_TEMP: f64 = 0.02;
const SA_SEED: u64 = 0x5EED_0404_5EED_0404;

pub(super) struct Controller {
    previous_center: Option<[f64; 2]>,
    velocity: [f64; 2],
}

impl Controller {
    pub(super) fn new() -> Self {
        Self {
            previous_center: None,
            velocity: [0.0; 2],
        }
    }

    pub(super) fn reset(&mut self) {
        self.previous_center = None;
        self.velocity = [0.0; 2];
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
                self.velocity[0] * 0.6 + measured[0] * 0.4,
                self.velocity[1] * 0.6 + measured[1] * 0.4,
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

        let mut avoidance = [0.0; 2];
        let mut max_strength = 0.0_f64;
        let samples = 4;

        for s in 1..=samples {
            let frac = s as f64 / samples as f64;
            let predicted = [
                state.center[0] + self.velocity[0] * LOOKAHEAD_STEPS * frac,
                state.center[1] + self.velocity[1] * LOOKAHEAD_STEPS * frac,
            ];

            for particle in particles(world) {
                if particle.kind != Kind::Asteroid {
                    continue;
                }
                let obstacle = [f64::from(particle.p.x), f64::from(particle.p.y)];
                let offset = delta(predicted, obstacle);
                let distance = norm(offset);
                let radius =
                    ship_radius + f64::from(particle.diameter) + AVOIDANCE_MARGIN;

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

        let clearance = 1.0 - max_strength.min(1.0);
        let distance_factor = (target_distance / 0.1).min(1.0);
        let desired_speed =
            MAX_SPEED * clearance * (0.3 + 0.7 * distance_factor);
        let desired_velocity = [
            guide[0] * desired_speed,
            guide[1] * desired_speed,
        ];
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

        if error > HEADING_TOLERANCE {
            [true, false]
        } else if error < -HEADING_TOLERANCE {
            [false, true]
        } else if acceleration_length > THRUST_EPSILON {
            [true, true]
        } else {
            [false, false]
        }
    }
}

pub(super) fn shortest_route(
    start: [f64; 2],
    stars: &[[f64; 2]],
) -> (f64, Vec<usize>) {
    if stars.is_empty() {
        return (0.0, Vec::new());
    }
    if stars.len() == 1 {
        return (distance(start, stars[0]), vec![0]);
    }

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

    (best_dist, best_route)
}

fn nearest_neighbor(start: [f64; 2], stars: &[[f64; 2]]) -> Vec<usize> {
    let mut remaining: Vec<usize> = (0..stars.len()).collect();
    let mut route = Vec::with_capacity(stars.len());
    let mut position = start;

    while !remaining.is_empty() {
        let mut best_idx = 0;
        let mut best_dist = f64::INFINITY;
        for (i, &star_idx) in remaining.iter().enumerate() {
            let d = distance(position, stars[star_idx]);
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
        total += distance(position, stars[index]);
        position = stars[index];
    }
    total
}

fn delta(from: [f64; 2], to: [f64; 2]) -> [f64; 2] {
    [
        wrap_coordinate(to[0] - from[0]),
        wrap_coordinate(to[1] - from[1]),
    ]
}

fn distance(from: [f64; 2], to: [f64; 2]) -> f64 {
    norm(delta(from, to))
}

fn norm(vector: [f64; 2]) -> f64 {
    vector[0].hypot(vector[1])
}

fn wrap_coordinate(value: f64) -> f64 {
    (value + 0.5).rem_euclid(1.0) - 0.5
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