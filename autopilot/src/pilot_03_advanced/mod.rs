use super::maths::{torus_delta, torus_distance, wrap_angle};
use super::{
    Asteroid, Kind, SHIP_PARTICLE_DIAMETER, ShipBlueprint, World, particles,
    ship_state,
};
use std::f64::consts::{PI, TAU};

const THRUST_PER_BOOSTER: f64 = 0.0001;
const ALIGN_ANGLE_TOLERANCE: f64 = 0.06;
const ROLLOUT_HORIZON: u32 = 120;
const MAX_DIRECT_BURN_STEPS: u32 = 400;
const CLEAR_CHECK_INTERVAL: u32 = 8;
const AVOID_COMMIT_STEPS: u32 = 3;
const INTERCEPT_BISECTION_STEPS: u32 = 16;
const ROLLOUT_BISECTION_STEPS: u32 = 10;
const ROLLOUT_GUIDANCE_INTERVAL: u32 = 4;
const TARGET_TOLERANCE: f64 = 0.000_001;
const HIT_RADIUS_MARGIN: f64 = 0.85;

pub(super) struct Controller {
    committed_action: [bool; 2],
    committed_steps: u32,
    last_target: Option<[f64; 2]>,
    cached_waypoint: Option<[f64; 2]>,
    waypoint_age: u32,
}

#[derive(Clone, Copy)]
struct Pose {
    pos: [f64; 2],
    vel: [f64; 2],
    heading: f64,
    omega: f64,
}

struct ShipKinematics {
    pose: Pose,
    booster_body_accel: [[f64; 2]; 2],
    booster_alpha: [f64; 2],
    max_accel: f64,
    pos_action: [bool; 2],
    neg_action: [bool; 2],
    alpha_pos: f64,
    alpha_neg: f64,
}

struct RolloutContext<'ctx> {
    kin: &'ctx ShipKinematics,
    nominal_action: [bool; 2],
    target: [f64; 2],
    waypoint: [f64; 2],
    initial_disp: [f64; 2],
    heading_to_target: bool,
    asteroids: &'ctx [Asteroid],
    ship_radius: f64,
    init_dist_sq: &'ctx [f64],
}

struct RolloutState {
    pose: Pose,
    active_waypoint: [f64; 2],
    goal_disp: [f64; 2],
    heading_to_target: bool,
    cached_desired: Option<f64>,
    contacts: u32,
    first_contact: u32,
}

#[derive(Clone, Copy)]
enum Override {
    Action([bool; 2]),
    Heading(f64),
    Brake,
}

struct RolloutOutcome {
    contacts: u32,
    first_contact: u32,
    hit: bool,
    hit_step: u32,
    est_total_steps: f64,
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

fn torus_distance_sq(a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = torus_delta(a[0] - b[0]);
    let dy = torus_delta(a[1] - b[1]);
    dx * dx + dy * dy
}

fn clearance(asteroid: &Asteroid, ship_radius: f64) -> f64 {
    asteroid.diameter * 0.5 + ship_radius + SHIP_PARTICLE_DIAMETER * 0.5
}

fn clear_segment_delta(
    start: [f64; 2],
    displacement: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> bool {
    let length_squared =
        displacement[0] * displacement[0] + displacement[1] * displacement[1];

    if length_squared <= f64::EPSILON {
        return true;
    }

    for asteroid in asteroids {
        let radius = clearance(asteroid, ship_radius);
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

fn clear_segment(
    start: [f64; 2],
    end: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> bool {
    clear_segment_delta(
        start,
        [
            torus_delta(end[0] - start[0]),
            torus_delta(end[1] - start[1]),
        ],
        asteroids,
        ship_radius,
    )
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
            let node = [
                (asteroid.position[0] + radius * angle.cos()).rem_euclid(1.0),
                (asteroid.position[1] + radius * angle.sin()).rem_euclid(1.0),
            ];
            let inside_other = asteroids.iter().any(|other| {
                let other_clearance = clearance(other, ship_radius);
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
                || !clear_segment(
                    nodes[current],
                    nodes[next],
                    asteroids,
                    ship_radius,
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
            return nodes[next];
        }
        next = previous;
    }

    target
}

fn extract_booster_kinematics(
    ship: &[super::Particle],
    blueprint: &ShipBlueprint,
    pose: Pose,
    inertia: f64,
) -> ([[f64; 2]; 2], [f64; 2], f64) {
    let count = ship.len() as f64;
    let forward = [pose.heading.sin(), pose.heading.cos()];
    let right = [pose.heading.cos(), -pose.heading.sin()];
    let mut booster_body_accel = [[0.0; 2]; 2];
    let mut booster_alpha = [0.0; 2];
    let mut world_accel_sum = [0.0; 2];

    for (slot, &booster_id) in blueprint.boosters.iter().enumerate() {
        let booster_index = booster_id as usize;
        let mut direction = [0.0; 2];

        for &(a, b) in &blueprint.links {
            let a_index = a as usize;
            let b_index = b as usize;

            if a_index == booster_index {
                direction[0] += torus_delta(
                    f64::from(ship[a_index].p.x)
                        - f64::from(ship[b_index].p.x),
                );
                direction[1] += torus_delta(
                    f64::from(ship[a_index].p.y)
                        - f64::from(ship[b_index].p.y),
                );
            } else if b_index == booster_index {
                direction[0] += torus_delta(
                    f64::from(ship[b_index].p.x)
                        - f64::from(ship[a_index].p.x),
                );
                direction[1] += torus_delta(
                    f64::from(ship[b_index].p.y)
                        - f64::from(ship[a_index].p.y),
                );
            }
        }

        let norm = direction[0].hypot(direction[1]).max(f64::EPSILON);
        let impulse = [
            -direction[0] / norm * THRUST_PER_BOOSTER,
            -direction[1] / norm * THRUST_PER_BOOSTER,
        ];
        let accel = [impulse[0] / count, impulse[1] / count];
        let relative = [
            torus_delta(f64::from(ship[booster_index].p.x) - pose.pos[0]),
            torus_delta(f64::from(ship[booster_index].p.y) - pose.pos[1]),
        ];

        booster_body_accel[slot] = [
            accel[0] * right[0] + accel[1] * right[1],
            accel[0] * forward[0] + accel[1] * forward[1],
        ];
        booster_alpha[slot] = (relative[1] * impulse[0]
            - relative[0] * impulse[1])
            / inertia.max(f64::EPSILON);
        world_accel_sum[0] += accel[0];
        world_accel_sum[1] += accel[1];
    }

    let max_accel = world_accel_sum[0].hypot(world_accel_sum[1]).max(1e-9);
    (booster_body_accel, booster_alpha, max_accel)
}

fn extract_kinematics(
    world: &World,
    blueprint: &ShipBlueprint,
) -> ShipKinematics {
    let state = ship_state(world, blueprint);
    let ship = &particles(world)[..blueprint.parts.len()];
    let count = ship.len() as f64;
    let mut vel = [0.0; 2];

    for particle in ship {
        vel[0] += torus_delta(
            f64::from(particle.p.x) - f64::from(particle.pp.x),
        ) / count;
        vel[1] += torus_delta(
            f64::from(particle.p.y) - f64::from(particle.pp.y),
        ) / count;
    }

    let mut rotation = 0.0;
    let mut inertia = 0.0;

    for particle in ship {
        let relative = [
            torus_delta(f64::from(particle.p.x) - state.center[0]),
            torus_delta(f64::from(particle.p.y) - state.center[1]),
        ];
        let motion = [
            torus_delta(f64::from(particle.p.x) - f64::from(particle.pp.x))
                - vel[0],
            torus_delta(f64::from(particle.p.y) - f64::from(particle.pp.y))
                - vel[1],
        ];
        rotation += relative[1] * motion[0] - relative[0] * motion[1];
        inertia += relative[0] * relative[0] + relative[1] * relative[1];
    }

    let pose = Pose {
        pos: state.center,
        vel,
        heading: state.heading,
        omega: rotation / inertia.max(f64::EPSILON),
    };
    let (booster_body_accel, booster_alpha, max_accel) =
        extract_booster_kinematics(ship, blueprint, pose, inertia);
    let (pos_action, neg_action, alpha_pos, alpha_neg) =
        if booster_alpha[0] >= booster_alpha[1] {
            (
                [true, false],
                [false, true],
                booster_alpha[0],
                booster_alpha[1],
            )
        } else {
            (
                [false, true],
                [true, false],
                booster_alpha[1],
                booster_alpha[0],
            )
        };

    ShipKinematics {
        pose,
        booster_body_accel,
        booster_alpha,
        max_accel,
        pos_action,
        neg_action,
        alpha_pos,
        alpha_neg,
    }
}

fn rotation_time(
    error: f64,
    omega: f64,
    alpha_pos: f64,
    alpha_neg: f64,
) -> f64 {
    let (err, vel, accel_to, accel_brake) = if error >= 0.0 {
        (error, omega, alpha_pos.max(1e-9), (-alpha_neg).max(1e-9))
    } else {
        (-error, -omega, (-alpha_neg).max(1e-9), alpha_pos.max(1e-9))
    };

    let stop = vel * vel / (2.0 * accel_brake);

    if vel >= 0.0 && err >= stop {
        let peak = ((2.0 * accel_to * accel_brake * err
            + accel_brake * vel * vel)
            / (accel_to + accel_brake))
            .sqrt();
        (peak - vel) / accel_to + peak / accel_brake
    } else if vel < 0.0 {
        let time_zero = -vel / accel_to;
        let extra = vel * vel / (2.0 * accel_to);
        let peak = (2.0 * accel_to * accel_brake * (err + extra)
            / (accel_to + accel_brake))
            .sqrt();
        time_zero + peak / accel_to + peak / accel_brake
    } else {
        let time_zero = vel / accel_brake;
        let overshoot = stop - err;
        let peak = (2.0 * accel_to * accel_brake * overshoot
            / (accel_to + accel_brake))
            .sqrt();
        time_zero + peak / accel_brake + peak / accel_to
    }
}

fn solve_intercept_time(
    displacement: [f64; 2],
    velocity: [f64; 2],
    max_accel: f64,
    turn_delay: f64,
    bisection_steps: u32,
) -> f64 {
    let dist_sq =
        displacement[0] * displacement[0] + displacement[1] * displacement[1];
    if dist_sq <= 1e-18 {
        return 0.0;
    }

    let delay = turn_delay.max(0.0);
    let speed_sq = velocity[0] * velocity[0] + velocity[1] * velocity[1];
    let speed = speed_sq.sqrt();
    let projection =
        displacement[0] * velocity[0] + displacement[1] * velocity[1];
    let eval = |time: f64| {
        let thrust_time = (time - delay).max(0.0);
        let miss_x = displacement[0] - velocity[0] * time;
        let miss_y = displacement[1] - velocity[1] * time;
        0.5 * max_accel * thrust_time * thrust_time - miss_x.hypot(miss_y)
    };

    // Bound miss distance by |displacement| + speed * time.
    let coast_bound = dist_sq.sqrt() + speed * delay;
    let thrust_bound =
        (speed + (speed_sq + 2.0 * max_accel * coast_bound).sqrt())
            / max_accel;
    let mut high = delay + thrust_bound;

    // Guard against floating-point rounding at the analytical bound.
    while high.is_finite() && eval(high) < 0.0 {
        high *= 2.0;
    }

    let closest_time = if speed_sq > 0.0 {
        projection / speed_sq
    } else {
        0.0
    };
    let mut low = if closest_time > 0.0 && eval(closest_time) >= 0.0 {
        high = high.min(closest_time);
        if closest_time <= delay { 0.0 } else { delay }
    } else {
        delay
    };

    // Required acceleration can have an early feasible local minimum.
    if projection > speed_sq * delay {
        let coefficient = 3.0 * projection - speed_sq * delay;
        let constant = 2.0 * dist_sq - projection * delay;
        let discriminant =
            coefficient * coefficient - 4.0 * speed_sq * constant;

        if discriminant >= 0.0 {
            let first_minimum =
                2.0 * constant / (coefficient + discriminant.sqrt());
            if first_minimum > delay && eval(first_minimum) >= 0.0 {
                high = high.min(first_minimum);
            }
        }
    }

    for _ in 0..bisection_steps {
        let mid = 0.5 * (low + high);
        if eval(mid) >= 0.0 {
            high = mid;
        } else {
            low = mid;
        }
    }

    high
}

fn intercept_for_displacement(
    pose: Pose,
    displacement: [f64; 2],
    kin: &ShipKinematics,
    bisection_steps: u32,
) -> (f64, f64) {
    if displacement[0].hypot(displacement[1]) <= 1e-9 {
        return (pose.heading, 0.0);
    }

    let direct_heading = displacement[0].atan2(displacement[1]);
    let speed_sq = pose.vel[0] * pose.vel[0] + pose.vel[1] * pose.vel[1];
    if speed_sq <= 1e-12 {
        let delay = rotation_time(
            wrap_angle(direct_heading - pose.heading),
            pose.omega,
            kin.alpha_pos,
            kin.alpha_neg,
        ) * 0.8;
        let time = solve_intercept_time(
            displacement,
            pose.vel,
            kin.max_accel,
            delay,
            bisection_steps,
        );
        return (direct_heading, time);
    }

    let first_time = solve_intercept_time(
        displacement,
        pose.vel,
        kin.max_accel,
        0.0,
        bisection_steps,
    );
    let first_vec = [
        displacement[0] - pose.vel[0] * first_time,
        displacement[1] - pose.vel[1] * first_time,
    ];
    let first_heading = if first_vec[0].hypot(first_vec[1]) <= 1e-9 {
        direct_heading
    } else {
        first_vec[0].atan2(first_vec[1])
    };
    let turn_delay = rotation_time(
        wrap_angle(first_heading - pose.heading),
        pose.omega,
        kin.alpha_pos,
        kin.alpha_neg,
    ) * 0.8;
    let time = solve_intercept_time(
        displacement,
        pose.vel,
        kin.max_accel,
        turn_delay,
        bisection_steps,
    );
    let aim = [
        displacement[0] - pose.vel[0] * time,
        displacement[1] - pose.vel[1] * time,
    ];
    let desired = if aim[0].hypot(aim[1]) <= 1e-9 {
        direct_heading
    } else {
        aim[0].atan2(aim[1])
    };

    (desired, time)
}


fn best_intercept(
    kin: &ShipKinematics,
    goal: [f64; 2],
    heading_to_target: bool,
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> ([f64; 2], f64, f64) {
    let base = [
        torus_delta(goal[0] - kin.pose.pos[0]),
        torus_delta(goal[1] - kin.pose.pos[1]),
    ];
    let (base_heading, base_time) = intercept_for_displacement(
        kin.pose,
        base,
        kin,
        INTERCEPT_BISECTION_STEPS,
    );

    if !heading_to_target {
        return (base, base_heading, base_time);
    }

    let mut best = (base, base_heading, base_time);
    for offset_x in [-1.0, 0.0, 1.0] {
        for offset_y in [-1.0, 0.0, 1.0] {
            if offset_x == 0.0 && offset_y == 0.0 {
                continue;
            }
            let displacement = [base[0] + offset_x, base[1] + offset_y];
            if !clear_segment_delta(
                kin.pose.pos,
                displacement,
                asteroids,
                ship_radius,
            ) {
                continue;
            }
            let (heading, time) = intercept_for_displacement(
                kin.pose,
                displacement,
                kin,
                INTERCEPT_BISECTION_STEPS,
            );
            if time < best.2 {
                best = (displacement, heading, time);
            }
        }
    }

    best
}

fn hits_target_with_both_boosters(
    kin: &ShipKinematics,
    displacement: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
    init_dist_sq: &[f64],
    max_steps: u32,
) -> bool {
    let hit_radius = ship_radius * HIT_RADIUS_MARGIN;
    let hit_radius_sq = hit_radius * hit_radius;
    let mut pose = kin.pose;
    let mut rel = [0.0; 2];

    for _ in 1..=max_steps {
        pose = step_kinematics(pose, kin, [true, true]);
        rel[0] += pose.vel[0];
        rel[1] += pose.vel[1];

        let blocked =
            asteroids.iter().enumerate().any(|(index, asteroid)| {
                let radius = clearance(asteroid, ship_radius);
                let dist_sq = torus_distance_sq(pose.pos, asteroid.position);
                dist_sq < radius * radius
                    && (init_dist_sq[index] >= radius * radius
                        || dist_sq < init_dist_sq[index])
            });
        if blocked {
            return false;
        }

        let dx = displacement[0] - rel[0];
        let dy = displacement[1] - rel[1];
        if dx * dx + dy * dy <= hit_radius_sq {
            return true;
        }
    }

    false
}

fn attitude_action(
    heading_error: f64,
    omega: f64,
    kin: &ShipKinematics,
) -> [bool; 2] {
    let brake_pos = (-kin.alpha_neg).max(1e-9);
    let brake_neg = kin.alpha_pos.max(1e-9);

    if heading_error.abs() <= ALIGN_ANGLE_TOLERANCE {
        let omega_next =
            omega + kin.booster_alpha[0] + kin.booster_alpha[1];
        let next_error = heading_error - omega_next;
        let predicted_rest = if omega_next >= 0.0 {
            next_error
                - (omega_next * omega_next / (2.0 * brake_pos)
                    - 0.5 * omega_next)
                    .max(0.0)
        } else {
            next_error
                + (omega_next * omega_next / (2.0 * brake_neg)
                    + 0.5 * omega_next)
                    .max(0.0)
        };
        if predicted_rest.abs() <= ALIGN_ANGLE_TOLERANCE {
            return [true, true];
        }
    }

    // Match Starlight's symplectic Euler step (omega += alpha; heading += omega).
    let resting_error = if omega > 0.0 {
        heading_error - omega * omega / (2.0 * brake_pos) + 0.5 * omega
    } else {
        heading_error + omega * omega / (2.0 * brake_neg) + 0.5 * omega
    };

    if resting_error > 0.0 {
        kin.pos_action
    } else {
        kin.neg_action
    }
}

fn step_kinematics(
    mut pose: Pose,
    kin: &ShipKinematics,
    action: [bool; 2],
) -> Pose {
    let forward = [pose.heading.sin(), pose.heading.cos()];
    let right = [pose.heading.cos(), -pose.heading.sin()];
    let mut accel = [0.0; 2];
    let mut alpha = 0.0;

    for slot in 0..2 {
        if action[slot] {
            let body = kin.booster_body_accel[slot];
            accel[0] += forward[0] * body[1] + right[0] * body[0];
            accel[1] += forward[1] * body[1] + right[1] * body[0];
            alpha += kin.booster_alpha[slot];
        }
    }

    pose.vel[0] += accel[0];
    pose.vel[1] += accel[1];
    pose.pos[0] = (pose.pos[0] + pose.vel[0]).rem_euclid(1.0);
    pose.pos[1] = (pose.pos[1] + pose.vel[1]).rem_euclid(1.0);
    pose.omega += alpha;
    pose.heading = wrap_angle(pose.heading + pose.omega);
    pose
}

fn choose_rollout_action(
    state: &mut RolloutState,
    kin: &ShipKinematics,
    override_plan: Option<(Override, u32)>,
    step: u32,
) -> [bool; 2] {
    // When an override ends, keep `goal_disp` on the selected periodic image
    // to avoid an artificial image flip in overridden rollouts. `cached_desired`
    // is never set while `step <= hold`, so guidance is recomputed on `hold + 1`.
    match override_plan {
        Some((Override::Action(forced), hold)) if step <= hold => forced,
        Some((Override::Heading(desired), hold)) if step <= hold => {
            attitude_action(
                wrap_angle(desired - state.pose.heading),
                state.pose.omega,
                kin,
            )
        }
        Some((Override::Brake, hold)) if step <= hold => {
            if state.pose.vel[0].hypot(state.pose.vel[1]) <= 1e-9 {
                [false; 2]
            } else {
                let brake_heading =
                    (-state.pose.vel[0]).atan2(-state.pose.vel[1]);
                attitude_action(
                    wrap_angle(brake_heading - state.pose.heading),
                    state.pose.omega,
                    kin,
                )
            }
        }
        _ => {
            let desired = match state.cached_desired {
                Some(previous)
                    if !step.is_multiple_of(ROLLOUT_GUIDANCE_INTERVAL) =>
                {
                    previous
                }
                _ => {
                    let (next, _) = intercept_for_displacement(
                        state.pose,
                        state.goal_disp,
                        kin,
                        ROLLOUT_BISECTION_STEPS,
                    );
                    state.cached_desired = Some(next);
                    next
                }
            };
            attitude_action(
                wrap_angle(desired - state.pose.heading),
                state.pose.omega,
                kin,
            )
        }
    }
}

fn record_asteroid_contacts(
    state: &mut RolloutState,
    ctx: &RolloutContext<'_>,
    step: u32,
) {
    for (index, asteroid) in ctx.asteroids.iter().enumerate() {
        let radius = clearance(asteroid, ctx.ship_radius);
        let radius_sq = radius * radius;
        let dist_sq = torus_distance_sq(state.pose.pos, asteroid.position);
        let init_sq = ctx.init_dist_sq[index];

        if dist_sq < radius_sq && (init_sq >= radius_sq || dist_sq < init_sq)
        {
            if state.contacts == 0 {
                state.first_contact = step;
            }
            state.contacts += 1;
        }
    }
}

fn simulate_rollout(
    ctx: &RolloutContext<'_>,
    override_plan: Option<(Override, u32)>,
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

fn is_better(candidate: &RolloutOutcome, best: &RolloutOutcome) -> bool {
    if (candidate.contacts == 0) != (best.contacts == 0) {
        return candidate.contacts == 0;
    }

    if candidate.contacts > 0 {
        if candidate.contacts != best.contacts {
            return candidate.contacts < best.contacts;
        }
        if candidate.first_contact != best.first_contact {
            return candidate.first_contact > best.first_contact;
        }
    }

    if candidate.hit != best.hit {
        return candidate.hit;
    }

    if candidate.hit {
        return candidate.hit_step < best.hit_step;
    }

    candidate.est_total_steps < best.est_total_steps
}

fn action_for_override(
    kin: &ShipKinematics,
    override_kind: Override,
) -> [bool; 2] {
    match override_kind {
        Override::Action(action) => action,
        Override::Heading(desired) => attitude_action(
            wrap_angle(desired - kin.pose.heading),
            kin.pose.omega,
            kin,
        ),
        Override::Brake => {
            if kin.pose.vel[0].hypot(kin.pose.vel[1]) <= 1e-9 {
                [false; 2]
            } else {
                let brake_heading =
                    (-kin.pose.vel[0]).atan2(-kin.pose.vel[1]);
                attitude_action(
                    wrap_angle(brake_heading - kin.pose.heading),
                    kin.pose.omega,
                    kin,
                )
            }
        }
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
            let outcome =
                simulate_rollout(ctx, Some((Override::Action(action), hold)));
            if is_better(&outcome, &best_outcome) {
                best_outcome = outcome;
                best_action = action;
            }
        }
    }

    for offset in [-1.5, -1.0, -0.55, 0.55, 1.0, 1.5] {
        let override_kind =
            Override::Heading(wrap_angle(nominal_heading + offset));
        let outcome = simulate_rollout(ctx, Some((override_kind, 30)));
        if is_better(&outcome, &best_outcome) {
            best_outcome = outcome;
            best_action = action_for_override(ctx.kin, override_kind);
        }
    }

    if ctx.kin.pose.vel[0].hypot(ctx.kin.pose.vel[1]) > 1e-5 {
        let brake_action = action_for_override(ctx.kin, Override::Brake);
        for hold in [24, 48, 80] {
            let outcome =
                simulate_rollout(ctx, Some((Override::Brake, hold)));
            if is_better(&outcome, &best_outcome) {
                best_outcome = outcome;
                best_action = brake_action;
            }
        }
    }

    best_action
}

impl Controller {
    pub(super) fn new() -> Self {
        Self {
            committed_action: [false; 2],
            committed_steps: 0,
            last_target: None,
            cached_waypoint: None,
            waypoint_age: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        self.committed_action = [false; 2];
        self.committed_steps = 0;
        self.last_target = None;
        self.cached_waypoint = None;
        self.waypoint_age = 0;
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
            self.waypoint_age = 0;
            return (target, true);
        }

        let stale = self.waypoint_age == 0
            || self.cached_waypoint.is_none_or(|cached| {
                let arrived = torus_distance_sq(center, cached)
                    <= ship_radius * ship_radius;
                arrived
                    || !clear_segment(center, cached, asteroids, ship_radius)
            });

        let next = if stale {
            let computed =
                navigation_target(center, target, asteroids, ship_radius);
            self.cached_waypoint = Some(computed);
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

        if target_changed || contact {
            self.committed_steps = 0;
            self.last_target = Some(target);
            self.cached_waypoint = None;
            self.waypoint_age = 0;
        }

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
        let nominal_outcome = simulate_rollout(&ctx, None);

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