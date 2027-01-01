use super::{Asteroid, Kind, ShipBlueprint, World, particles, ship_state};
use std::f64::consts::PI;

const MAX_SPEED: f64 = 0.006;
const LOOKAHEAD_STEPS: f64 = 16.0;
const HEADING_TOLERANCE: f64 = 0.06;
const THRUST_EPSILON: f64 = 0.00001;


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
                self.velocity[0] * 0.5 + measured[0] * 0.5,
                self.velocity[1] * 0.5 + measured[1] * 0.5,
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

        let predicted = [
            state.center[0] + self.velocity[0] * LOOKAHEAD_STEPS,
            state.center[1] + self.velocity[1] * LOOKAHEAD_STEPS,
        ];
        let mut avoidance = [0.0; 2];
        let mut avoidance_strength = 0.0_f64;

        for particle in particles(world) {
            if particle.kind != Kind::Asteroid {
                continue;
            }

            let offset = delta(
                predicted,
                [
                    f64::from(particle.p.x),
                    f64::from(particle.p.y),
                ],
            );
            let distance = norm(offset);
            let radius =
                ship_radius + f64::from(particle.diameter) + 0.025;

            if distance < radius {
                let strength = (radius - distance) / radius;
                let scale = strength / distance.max(0.01);
                avoidance[0] -= offset[0] * scale;
                avoidance[1] -= offset[1] * scale;
                avoidance_strength += strength;
            }
        }

        let avoidance_strength = avoidance_strength.min(1.0);
        let avoidance_length = norm(avoidance);
        let mut guide = target_direction;

        if avoidance_length > f64::EPSILON {
            let weight = 3.0 * avoidance_strength;
            guide[0] += avoidance[0] / avoidance_length * weight;
            guide[1] += avoidance[1] / avoidance_length * weight;
        }

        let guide_length = norm(guide);
        if guide_length > f64::EPSILON {
            guide[0] /= guide_length;
            guide[1] /= guide_length;
        }

        let desired_speed = MAX_SPEED.min(target_distance * 0.12)
            * (1.0 - 0.65 * avoidance_strength);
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

        let turning_booster = if error > HEADING_TOLERANCE {
            Some(0)
        } else if error < -HEADING_TOLERANCE {
            Some(1)
        } else {
            None
        };

        if let Some(index) = turning_booster {
            let mut command = [false; 2];
            command[index] = true;
            command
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
    let mut remaining: Vec<usize> = (0..stars.len()).collect();
    let mut route = Vec::with_capacity(remaining.len());
    let mut position = start;

    while !remaining.is_empty() {
        let mut best = 0;
        let mut best_distance = f64::INFINITY;

        for (remaining_index, &star_index) in remaining.iter().enumerate() {
            let candidate = distance(position, stars[star_index]);
            if candidate < best_distance {
                best = remaining_index;
                best_distance = candidate;
            }
        }

        let star_index = remaining.remove(best);
        route.push(star_index);
        position = stars[star_index];
    }

    improve_route(start, stars, &mut route);
    let planned_distance = route_distance(start, stars, &route);
    (planned_distance, route)
}

fn improve_route(
    start: [f64; 2],
    stars: &[[f64; 2]],
    route: &mut [usize],
) {
    if route.len() < 3 {
        return;
    }

    loop {
        let mut improved = false;

        for i in 0..route.len() - 1 {
            for j in i + 1..route.len() {
                let before = if i == 0 {
                    start
                } else {
                    stars[route[i - 1]]
                };
                let first = stars[route[i]];
                let last = stars[route[j]];
                let after = route.get(j + 1).map(|&index| stars[index]);

                let old_distance = distance(before, first)
                    + after.map_or(0.0, |next| distance(last, next));
                let new_distance = distance(before, last)
                    + after.map_or(0.0, |next| distance(first, next));

                if new_distance + 1e-12 < old_distance {
                    route[i..=j].reverse();
                    improved = true;
                }
            }
        }

        if !improved {
            return;
        }
    }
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