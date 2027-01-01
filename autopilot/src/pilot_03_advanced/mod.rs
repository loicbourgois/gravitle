use super::maths::{torus_delta, torus_distance, wrap_angle};
use super::{
    Asteroid, Kind, SHIP_PARTICLE_DIAMETER, ShipBlueprint, World, particles,
    ship_state,
};
use std::f64::consts::{PI, TAU};

pub(super) struct Controller {
    action: [bool; 2],
    remaining: u32,
}

struct Rollout {
    world: World,
    action: [bool; 2],
    steps: u32,
    contacts: u32,
    fuel: u32,
    hit: bool,
    cost: f64,
}

pub(super) fn shortest_route(
    start: [f64; 2],
    stars: &[[f64; 2]],
    remaining: &[usize],
) -> (f64, Vec<usize>) {
    if remaining.is_empty() {
        return (0.0, Vec::new());
    }

    let mut best = (f64::INFINITY, Vec::new());

    for &index in remaining {
        let rest: Vec<usize> = remaining
            .iter()
            .copied()
            .filter(|&candidate| candidate != index)
            .collect();
        let (tail_distance, mut route) =
            shortest_route(stars[index], stars, &rest);
        let distance = torus_distance(start, stars[index]) + tail_distance;

        if distance < best.0 {
            route.insert(0, index);
            best = (distance, route);
        }
    }

    best
}

fn clearance(asteroid: &Asteroid, ship_radius: f64) -> f64 {
    asteroid.diameter * 0.5 + ship_radius + SHIP_PARTICLE_DIAMETER * 0.5
}

fn clear_segment(
    start: [f64; 2],
    end: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> bool {
    let displacement = [
        torus_delta(end[0] - start[0]),
        torus_delta(end[1] - start[1]),
    ];
    let length_squared =
        displacement[0] * displacement[0] + displacement[1] * displacement[1];

    if length_squared <= f64::EPSILON {
        return true;
    }

    for asteroid in asteroids {
        let radius = clearance(asteroid, ship_radius);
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
                if distance_squared < radius * radius && projection > 0.0 {
                    return false;
                }
            }
        }
    }

    true
}

fn navigation_target(
    start: [f64; 2],
    target: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> [f64; 2] {
    if clear_segment(start, target, asteroids, ship_radius) {
        return target;
    }

    let mut nodes = vec![start, target];

    for asteroid in asteroids {
        // The additional radius keeps adjacent polygon chords outside clearance.
        let radius = clearance(asteroid, ship_radius) / (PI / 16.0).cos()
            + SHIP_PARTICLE_DIAMETER * 0.5;

        for index in 0..16 {
            let angle = TAU * f64::from(index) / 16.0;
            nodes.push([
                (asteroid.position[0] + radius * angle.cos()).rem_euclid(1.0),
                (asteroid.position[1] + radius * angle.sin()).rem_euclid(1.0),
            ]);
        }
    }

    let mut distances = vec![f64::INFINITY; nodes.len()];
    let mut parents = vec![None; nodes.len()];
    let mut visited = vec![false; nodes.len()];
    distances[0] = 0.0;

    for _ in 0..nodes.len() {
        let Some(current) = (0..nodes.len())
            .filter(|&index| !visited[index])
            .min_by(|&left, &right| {
                distances[left].total_cmp(&distances[right])
            })
        else {
            break;
        };

        if !distances[current].is_finite() || current == 1 {
            break;
        }

        visited[current] = true;

        for next in 0..nodes.len() {
            if visited[next]
                || !clear_segment(
                    nodes[current],
                    nodes[next],
                    asteroids,
                    ship_radius,
                )
            {
                continue;
            }

            let distance =
                distances[current] + torus_distance(nodes[current], nodes[next]);

            if distance < distances[next] {
                distances[next] = distance;
                parents[next] = Some(current);
            }
        }
    }

    let mut next = 1;
    while let Some(previous) = parents[next] {
        if previous == 0 {
            return nodes[next];
        }
        next = previous;
    }

    target
}

fn prediction_world(source: &World, blueprint: &ShipBlueprint) -> World {
    let mut prediction = World::new();
    prediction.step = source.step;

    // run_step resets transient responses and recomputes predicted positions.
    // Position, previous position, kind, activation, and links determine motion.
    for particle in particles(source) {
        let index = prediction.add_particle(
            particle.p.x,
            particle.p.y,
            particle.diameter,
            particle.kind,
            particle.user_kind,
        );
        prediction.set_particle_pp(index, particle.pp.x, particle.pp.y);
        prediction.set_particle_activated(index, particle.activated);
    }

    for &(a, b) in &blueprint.links {
        prediction.add_link(a, b);
    }

    prediction
}

fn rollout_cost(
    rollout: &Rollout,
    blueprint: &ShipBlueprint,
    waypoint: [f64; 2],
) -> f64 {
    let penalties =
        250.0 * f64::from(rollout.contacts) + 0.001 * f64::from(rollout.fuel);

    if rollout.hit {
        return -10_000.0 + f64::from(rollout.steps) + penalties;
    }

    let state = ship_state(&rollout.world, blueprint);
    let ship = &particles(&rollout.world)[..blueprint.parts.len()];
    let count = ship.len() as f64;
    let mut velocity = [0.0; 2];

    for particle in ship {
        velocity[0] += f64::from(particle.p.x - particle.pp.x) / count;
        velocity[1] += f64::from(particle.p.y - particle.pp.y) / count;
    }

    let mut rotation = 0.0;
    let mut inertia = 0.0;

    for particle in ship {
        let relative = [
            torus_delta(f64::from(particle.p.x) - state.center[0]),
            torus_delta(f64::from(particle.p.y) - state.center[1]),
        ];
        let motion = [
            f64::from(particle.p.x - particle.pp.x) - velocity[0],
            f64::from(particle.p.y - particle.pp.y) - velocity[1],
        ];
        rotation += relative[1] * motion[0] - relative[0] * motion[1];
        inertia += relative[0] * relative[0] + relative[1] * relative[1];
    }

    let angular_velocity = rotation / inertia.max(f64::EPSILON);
    let displacement = [
        torus_delta(waypoint[0] - state.center[0]),
        torus_delta(waypoint[1] - state.center[1]),
    ];
    let distance = displacement[0].hypot(displacement[1]);
    let speed = (0.000_02 * distance).sqrt().clamp(0.0005, 0.003);
    let correction = [
        displacement[0] / distance.max(f64::EPSILON) * speed - velocity[0],
        displacement[1] / distance.max(f64::EPSILON) * speed - velocity[1],
    ];
    let heading_error =
        wrap_angle(correction[0].atan2(correction[1]) - state.heading);

    300.0 * distance
        + 2_000.0 * correction[0].hypot(correction[1])
        + 2.0 * heading_error * heading_error
        + 2_000.0 * angular_velocity * angular_velocity
        + penalties
}

impl Controller {
    pub(super) fn new() -> Self {
        Self {
            action: [false; 2],
            remaining: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        self.action = [false; 2];
        self.remaining = 0;
    }

    pub(super) fn command(
        &mut self,
        world: &World,
        blueprint: &ShipBlueprint,
        target: [f64; 2],
        asteroids: &[Asteroid],
        ship_radius: f64,
    ) -> [bool; 2] {
        let contact = particles(world).iter().any(|particle| {
            particle.kind == Kind::Asteroid
                && particle.collision_response_count > 0
        });

        if self.remaining > 0 && !contact {
            self.remaining -= 1;
            return self.action;
        }

        let Some(target_index) = particles(world).iter().position(|particle| {
            particle.kind == Kind::Unlighted
                && torus_distance(
                    [f64::from(particle.p.x), f64::from(particle.p.y)],
                    target,
                ) < 0.000_001
        }) else {
            self.reset();
            return self.action;
        };

        let waypoint = navigation_target(
            ship_state(world, blueprint).center,
            target,
            asteroids,
            ship_radius,
        );
        let mut beam = vec![Rollout {
            world: prediction_world(world, blueprint),
            action: [false; 2],
            steps: 0,
            contacts: 0,
            fuel: 0,
            hit: false,
            cost: 0.0,
        }];

        // Search binary thrust sequences over a 120-step receding horizon.
        for (depth, duration) in [8_u32, 16, 32, 64].into_iter().enumerate() {
            let mut candidates = Vec::new();

            for node in beam {
                if node.hit {
                    candidates.push(node);
                    continue;
                }

                for action in [
                    [false, false],
                    [true, false],
                    [false, true],
                    [true, true],
                ] {
                    let mut candidate = Rollout {
                        world: prediction_world(&node.world, blueprint),
                        action: if depth == 0 { action } else { node.action },
                        steps: node.steps,
                        contacts: node.contacts,
                        fuel: node.fuel,
                        hit: false,
                        cost: 0.0,
                    };

                    for index in 0..2 {
                        candidate.world.set_particle_activated(
                            blueprint.boosters[index],
                            u32::from(action[index]),
                        );
                    }

                    for _ in 0..duration {
                        candidate.world.run_step();
                        candidate.steps += 1;
                        candidate.fuel +=
                            u32::from(action[0]) + u32::from(action[1]);

                        let snapshot = particles(&candidate.world);
                        if snapshot.iter().any(|particle| {
                            particle.kind == Kind::Asteroid
                                && particle.collision_response_count > 0
                        }) {
                            candidate.contacts += 1;
                        }

                        if snapshot[target_index].kind == Kind::Lighted {
                            candidate.hit = true;
                            break;
                        }
                    }

                    candidate.cost =
                        rollout_cost(&candidate, blueprint, waypoint);
                    candidates.push(candidate);
                }
            }

            candidates.sort_by(|left, right| left.cost.total_cmp(&right.cost));
            candidates.truncate(4);
            beam = candidates;
        }

        self.action = beam.first().map_or([false; 2], |best| best.action);
        self.remaining = 7;
        self.action
    }
}