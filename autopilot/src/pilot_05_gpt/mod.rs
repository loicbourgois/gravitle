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
const BEAM_WIDTH: usize = 6;
const CONTROL_PERIOD: u32 = 4;


#[derive(Default)]
pub(super) struct Controller {
    last_command: [bool; 2],
    remaining_steps: u32,
}

struct Candidate {
    world: World,
    first_command: [bool; 2],
    steps: u32,
    contact_cost: f64,
    complete: bool,
    score: f64,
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
        if self.remaining_steps > 0 {
            self.remaining_steps -= 1;
            return self.last_command;
        }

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

        let mut beam = vec![Candidate {
            world: copy_world(world),
            first_command: [false; 2],
            steps: 0,
            contact_cost: 0.0,
            complete: false,
            score: 0.0,
        }];

        for duration in [CONTROL_PERIOD, 8, 16, 32] {
            let mut candidates = Vec::with_capacity(BEAM_WIDTH * COMMANDS.len());

            for node in beam {
                if node.complete {
                    candidates.push(node);
                    continue;
                }

                for command in COMMANDS {
                    let mut candidate = Candidate {
                        world: copy_world(&node.world),
                        first_command: if node.steps == 0 {
                            command
                        } else {
                            node.first_command
                        },
                        steps: node.steps,
                        contact_cost: node.contact_cost,
                        complete: false,
                        score: 0.0,
                    };

                    for (index, activated) in command.into_iter().enumerate() {
                        candidate.world.set_particle_activated(
                            blueprint.boosters[index],
                            u32::from(activated),
                        );
                    }

                    for _ in 0..duration {
                        candidate.world.run_step();
                        candidate.steps += 1;

                        let snapshot = particles(&candidate.world);
                        if snapshot.iter().any(|particle| {
                            particle.kind == Kind::Asteroid
                                && particle.collision_response_count > 0
                        }) {
                            candidate.contact_cost += 8.0;
                        }

                        candidate.complete = target_index.is_some_and(|index| {
                            snapshot[index].kind == Kind::Lighted
                        });

                        if candidate.complete {
                            break;
                        }
                    }

                    candidate.score = if candidate.complete {
                        -1_000_000.0 + f64::from(candidate.steps)
                    } else {
                        f64::from(candidate.steps)
                            + candidate.contact_cost
                            + estimate_remaining(
                                &candidate.world,
                                blueprint,
                                target,
                                ship_radius,
                            )
                    };
                    candidates.push(candidate);
                }
            }

            candidates.sort_unstable_by(|left, right| {
                left.score.total_cmp(&right.score)
            });
            candidates.truncate(BEAM_WIDTH);
            beam = candidates;
        }

        self.last_command = beam
            .first()
            .map_or([false; 2], |candidate| candidate.first_command);
        self.remaining_steps = CONTROL_PERIOD - 1;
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
    let delta = [
        maths::torus_delta(target[0] - state.center[0]),
        maths::torus_delta(target[1] - state.center[1]),
    ];
    let distance = delta[0].hypot(delta[1]);

    if distance < 1.0e-9 {
        return 0.0;
    }

    let closing_speed =
        (velocity[0] * delta[0] + velocity[1] * delta[1]) / distance;
    let lateral_speed =
        (velocity[0] * delta[1] - velocity[1] * delta[0]) / distance;

    // Optimistic acceleration scale; rollouts themselves use exact physics.
    let acceleration = 0.0002 / count;
    let remaining = (distance - SHIP_PARTICLE_DIAMETER * 0.5).max(0.0);
    let travel_time = (
        (closing_speed * closing_speed + 2.0 * acceleration * remaining)
            .sqrt()
            - closing_speed
    ) / acceleration;
    let heading_error = (
        delta[0].atan2(delta[1]) - state.heading + PI
    )
        .rem_euclid(TAU)
        - PI;

    let clearance_cost = snapshot
        .iter()
        .filter(|particle| particle.kind == Kind::Asteroid)
        .map(|particle| {
            let clearance = torus_distance(
                state.center,
                particle_position(particle),
            ) - ship_radius
                - f64::from(particle.diameter) * 0.5;
            (0.005 - clearance).max(0.0) * 1000.0
        })
        .fold(0.0_f64, f64::max);

    travel_time
        + 0.35 * lateral_speed.abs() / acceleration
        + 3.0 * heading_error.abs()
        + clearance_cost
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