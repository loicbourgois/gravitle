use super::maths::{torus_delta, torus_distance, wrap_angle};
use super::{Asteroid, SHIP_PARTICLE_DIAMETER, ShipState};
pub(super) struct Controller;

#[expect(
    clippy::unused_self,
    reason = "The naive pilot is stateless but uses the same controller interface."
)]
impl Controller {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn reset(&self) {}

    pub(super) fn command(
        &self,
        state: &ShipState,
        target: [f64; 2],
        asteroids: &[Asteroid],
        ship_radius: f64,
    ) -> [bool; 2] {
        command(state, target, asteroids, ship_radius)
    }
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

fn navigation_target(
    state: &ShipState,
    target: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> [f64; 2] {
    let displacement = [
        torus_delta(target[0] - state.center[0]),
        torus_delta(target[1] - state.center[1]),
    ];
    let distance = displacement[0].hypot(displacement[1]);
    if distance <= f64::EPSILON {
        return target;
    }

    let direction = [displacement[0] / distance, displacement[1] / distance];
    let normal = [-direction[1], direction[0]];
    let mut obstruction: Option<(f64, [f64; 2])> = None;

    for asteroid in asteroids {
        let radius =
            asteroid.diameter * 0.5 + ship_radius + SHIP_PARTICLE_DIAMETER;
        let relative = [
            torus_delta(asteroid.position[0] - state.center[0]),
            torus_delta(asteroid.position[1] - state.center[1]),
        ];

        for offset_x in [-1.0, 0.0, 1.0] {
            for offset_y in [-1.0, 0.0, 1.0] {
                let center = [relative[0] + offset_x, relative[1] + offset_y];
                let along = center[0] * direction[0] + center[1] * direction[1];
                let lateral = center[0] * normal[0] + center[1] * normal[1];

                if along <= 0.0 || along >= distance || lateral.abs() >= radius {
                    continue;
                }

                let entry = along - (radius * radius - lateral * lateral).sqrt();

                if obstruction.is_none_or(|(nearest, _)| entry < nearest) {
                    let side = if lateral >= 0.0 { -1.0 } else { 1.0 };
                    let offset = side * radius * 1.5;
                    let waypoint = [
                        (state.center[0] + center[0] + normal[0] * offset)
                            .rem_euclid(1.0),
                        (state.center[1] + center[1] + normal[1] * offset)
                            .rem_euclid(1.0),
                    ];
                    obstruction = Some((entry, waypoint));
                }
            }
        }
    }

    obstruction.map_or(target, |(_, waypoint)| waypoint)
}

pub(super) fn command(
    state: &ShipState,
    target: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> [bool; 2] {
    let waypoint = navigation_target(state, target, asteroids, ship_radius);
    let dx = torus_delta(waypoint[0] - state.center[0]);
    let dy = torus_delta(waypoint[1] - state.center[1]);
    let error = wrap_angle(dx.atan2(dy) - state.heading);

    if error > 0.08 {
        [true, false]
    } else if error < -0.08 {
        [false, true]
    } else {
        [true, true]
    }
}