use super::{
    Asteroid, Kind, Particle, SHIP_PARTICLE_DIAMETER, ShipBlueprint,
    UserKind, World, maths, particles, ship_state,
};
use maths::torus_distance;
use std::f64::consts::{PI, TAU};


const COMMANDS: [[bool; 2]; 4] = [
    [false, false],
    [true, false],
    [false, true],
    [true, true],
];
const CONTROL_PERIOD: u32 = 4;


#[derive(Default)]
pub(super) struct Controller {
    last_command: [bool; 2],
    command_until: u32,
    target_index: Option<usize>,
}


impl Controller {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn command(
        &mut self,
        world: &World,
        blueprint: &ShipBlueprint,
        target: [f64; 2],
        _asteroids: &[Asteroid],
        ship_radius: f64,
    ) -> [bool; 2] {
        let target_index = particles(world)
            .iter()
            .enumerate()
            .filter(|(_, particle)| particle.kind == Kind::Unlighted)
            .min_by(|(_, left), (_, right)| {
                torus_distance(particle_position(left), target).total_cmp(
                    &torus_distance(particle_position(right), target),
                )
            })
            .map(|(index, _)| index);

        let Some(target_index) = target_index else {
            self.reset();
            return [false; 2];
        };

        if world.step < self.command_until
            && self.target_index == Some(target_index)
        {
            return self.last_command;
        }

        self.last_command = search_command(
            world,
            blueprint,
            target,
            target_index,
            ship_radius,
        );
        self.target_index = Some(target_index);
        self.command_until = world.step.saturating_add(CONTROL_PERIOD);
        self.last_command
    }
}

fn particle_position(particle: &Particle) -> [f64; 2] {
    [f64::from(particle.p.x), f64::from(particle.p.y)]
}

fn copy_world(source: &World) -> World {
    let mut copy = World::new();

    // Other per-particle physics fields are recomputed by run_step().
    for particle in particles(source) {
        let index = copy.add_particle(
            particle.p.x,
            particle.p.y,
            particle.diameter,
            particle.kind,
            UserKind::User,
        );
        copy.set_particle_pp_x(index, particle.pp.x);
        copy.set_particle_pp_y(index, particle.pp.y);
        copy.set_particle_activated(index, particle.activated);
    }

    // SAFETY: source owns this initialized link slice and remains immutably
    // borrowed while it is read. Only the separate copy is mutated.
    let links = unsafe {
        std::slice::from_raw_parts(
            source.links(),
            source.links_count() as usize,
        )
    };
    for link in links {
        copy.add_link(link.a, link.b);
    }

    copy.step = source.step;
    copy
}

fn estimate_turn_time(
    heading_error: f64,
    angular_velocity: f64,
    angular_acceleration: f64,
) -> f64 {
    let stopping_angle = angular_velocity * angular_velocity.abs()
        / (2.0 * angular_acceleration);
    let base_rotation = ((stopping_angle - heading_error) / TAU).floor();

    // The best equivalent heading brackets the current stopping angle.
    [base_rotation, base_rotation + 1.0]
        .into_iter()
        .map(|rotation| {
            let displacement = heading_error + rotation * TAU;
            let direction = if displacement < stopping_angle {
                -1.0
            } else {
                1.0
            };
            let peak_speed = (
                0.5 * angular_velocity * angular_velocity
                    + direction * angular_acceleration * displacement
            )
                .max(0.0)
                .sqrt();

            // Accelerate to the peak rate, then brake to zero.
            ((2.0 * peak_speed - direction * angular_velocity)
                / angular_acceleration)
                .max(0.0)
        })
        .fold(f64::INFINITY, f64::min)
}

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


fn search_command(
    world: &World,
    blueprint: &ShipBlueprint,
    target: [f64; 2],
    target_index: usize,
    ship_radius: f64,
) -> [bool; 2] {
    const SEARCH_DEPTH: u32 = 3;
    const BEAM_WIDTH: usize = 2;

    struct Branch {
        world: World,
        first_command: [bool; 2],
        contact_cost: f64,
        score: f64,
    }

    let mut beam = vec![Branch {
        world: copy_world(world),
        first_command: COMMANDS[0],
        contact_cost: 0.0,
        score: 0.0,
    }];

    for depth in 0..SEARCH_DEPTH {
        let mut next = Vec::with_capacity(beam.len() * COMMANDS.len());
        let mut best_hit: Option<(u32, [bool; 2])> = None;

        for branch in &beam {
            'commands: for command in COMMANDS {
                let mut predicted = copy_world(&branch.world);
                let mut contact_cost = branch.contact_cost;
                let first_command = if depth == 0 {
                    command
                } else {
                    branch.first_command
                };

                for (index, activated) in command.into_iter().enumerate() {
                    predicted.set_particle_activated(
                        blueprint.boosters[index],
                        u32::from(activated),
                    );
                }

                for step in 1..=CONTROL_PERIOD {
                    predicted.run_step();

                    let snapshot = particles(&predicted);
                    if snapshot.iter().any(|particle| {
                        particle.kind == Kind::Asteroid
                            && particle.collision_response_count > 0
                    }) {
                        contact_cost += 8.0;
                    }

                    if snapshot[target_index].kind == Kind::Lighted {
                        let elapsed = depth * CONTROL_PERIOD + step;

                        if best_hit
                            .as_ref()
                            .is_none_or(|(best, _)| elapsed < *best)
                        {
                            best_hit = Some((elapsed, first_command));
                        }

                        continue 'commands;
                    }
                }

                let score = f64::from((depth + 1) * CONTROL_PERIOD)
                    + contact_cost
                    + estimate_remaining(
                        &predicted,
                        blueprint,
                        target,
                        ship_radius,
                    );

                next.push(Branch {
                    world: predicted,
                    first_command,
                    contact_cost,
                    score,
                });
            }
        }

        // Earlier depths have already been checked for every retained branch.
        if let Some((_, command)) = best_hit {
            return command;
        }

        next.sort_by(|left, right| left.score.total_cmp(&right.score));
        next.truncate(BEAM_WIDTH);
        beam = next;
    }

    beam.first()
        .map_or(COMMANDS[0], |branch| branch.first_command)
}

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

pub(super) fn shortest_route(
    start: [f64; 2],
    stars: &[[f64; 2]],
) -> (f64, Vec<usize>) {
    if stars.is_empty() {
        return (0.0, Vec::new());
    }

    let mut best = (f64::INFINITY, Vec::new());

    // Try every first star, then improve each open route with 2-opt.
    for first in 0..stars.len() {
        let mut route = vec![first];
        let mut remaining: Vec<usize> = (0..stars.len())
            .filter(|&index| index != first)
            .collect();
        let mut position = stars[first];

        while !remaining.is_empty() {
            let next = (0..remaining.len())
                .min_by(|&left, &right| {
                    torus_distance(position, stars[remaining[left]]).total_cmp(
                        &torus_distance(position, stars[remaining[right]]),
                    )
                })
                .unwrap_or(0);
            let index = remaining.swap_remove(next);
            route.push(index);
            position = stars[index];
        }

        loop {
            let mut improved = false;

            for left in 0..route.len() {
                for right in left + 1..route.len() {
                    let before = if left == 0 {
                        start
                    } else {
                        stars[route[left - 1]]
                    };
                    let first_position = stars[route[left]];
                    let last_position = stars[route[right]];
                    let mut old = torus_distance(before, first_position);
                    let mut new = torus_distance(before, last_position);

                    if right + 1 < route.len() {
                        let after = stars[route[right + 1]];
                        old += torus_distance(last_position, after);
                        new += torus_distance(first_position, after);
                    }

                    if new + 1.0e-12 < old {
                        route[left..=right].reverse();
                        improved = true;
                    }
                }
            }

            if !improved {
                break;
            }
        }

        let (distance, _) = route.iter().fold(
            (0.0, start),
            |(distance, previous), &index| {
                let next = stars[index];
                (distance + torus_distance(previous, next), next)
            },
        );

        if distance < best.0 {
            best = (distance, route);
        }
    }

    best
}