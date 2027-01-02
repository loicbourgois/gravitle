use super::maths::{torus_delta, torus_distance};
use super::{Asteroid, Kind, ShipBlueprint, World, particles};
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::f64::consts::PI;

const THRUST: f64 = 0.0001;
const GRID_SIZE: usize = 64;
const PATH_CLEAR_MARGIN: f64 = 0.012;
const SOFT_MARGIN: f64 = 0.045;
const TURN_MARGIN: f64 = 0.85;
const REPLAN_INTERVAL: u32 = 45;
const MAX_REPLAN_DRIFT: f64 = 0.05;
const HELD_KARP_MAX_STARS: usize = 12;
const FINAL_HIT_RADIUS_FACTOR: f64 = 0.6;
const FINAL_HIT_RADIUS_PAD: f64 = 0.005;

fn final_hit_radius(ship_radius: f64) -> f64 {
    ship_radius * FINAL_HIT_RADIUS_FACTOR + FINAL_HIT_RADIUS_PAD
}

pub(super) struct Controller {
    map: Option<ObstacleMap>,
    waypoints: Vec<[f64; 2]>,
    waypoint_idx: usize,
    steps_since_plan: u32,
    last_target: Option<[f64; 2]>,
    plan_origin: Option<[f64; 2]>,
}

impl Controller {
    pub(super) fn command(
        &mut self,
        world: &World,
        blueprint: &ShipBlueprint,
        target: [f64; 2],
        _: &[Asteroid],
        ship_radius: f64,
    ) -> [bool; 2] {
        self.refresh_map(world);
        let kin = Kinematics::from_world(world, blueprint);
        self.update_waypoints(kin.center, target, ship_radius);

        let Some(map) = self.map.as_ref() else {
            return [false, false];
        };

        let goal = self
            .waypoints
            .get(self.waypoint_idx)
            .copied()
            .unwrap_or(target);
        let is_final = self.waypoint_idx + 1 >= self.waypoints.len();
        let next_goal = if is_final {
            target
        } else {
            self.waypoints[self.waypoint_idx + 1]
        };
        let dist_to_goal = torus_distance(kin.center, goal);

        if let Some(avoid_dir) =
            map.avoidance_vector(&kin, ship_radius, goal, is_final)
        {
            return attitude_command(&kin, avoid_dir, true, true);
        }

        if is_final {
            let next_star = next_star_after(world, goal);
            match final_guidance(&kin, map, goal, next_star, ship_radius) {
                Guidance::Direct(cmd) => cmd,
                Guidance::Steer { accel, thrust } => attitude_command(
                    &kin,
                    accel,
                    thrust,
                    dist_to_goal < ship_radius * 5.0,
                ),
            }
        } else if let Some((accel, thrust)) =
            cruise_guidance(&kin, goal, next_goal, ship_radius)
        {
            attitude_command(&kin, accel, thrust, false)
        } else {
            [false, false]
        }
    }
    
    pub(super) fn new() -> Self {
        Self {
            map: None,
            waypoints: Vec::new(),
            waypoint_idx: 0,
            steps_since_plan: 0,
            last_target: None,
            plan_origin: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.waypoints.clear();
        self.waypoint_idx = 0;
        self.steps_since_plan = 0;
        self.last_target = None;
        self.plan_origin = None;
    }

    fn refresh_map(&mut self, world: &World) {
        let asteroids: Vec<([f64; 2], f64)> = particles(world)
            .iter()
            .filter(|particle| particle.kind == Kind::Asteroid)
            .map(|particle| {
                (
                    [f64::from(particle.p.x), f64::from(particle.p.y)],
                    f64::from(particle.diameter) * 0.5,
                )
            })
            .collect();

        let rebuild_map = match &self.map {
            Some(existing) => !existing.matches(&asteroids),
            None => true,
        };
        if rebuild_map {
            self.map = Some(ObstacleMap::build(asteroids));
            self.waypoints.clear();
            self.waypoint_idx = 0;
            self.plan_origin = None;
        }
    }

    fn update_waypoints(
        &mut self,
        center: [f64; 2],
        target: [f64; 2],
        ship_radius: f64,
    ) {
        let Some(map) = self.map.as_ref() else {
            return;
        };

        let target_changed = match self.last_target {
            Some(prev) => !points_equal(prev, target),
            None => true,
        };

        let drifted = if self.waypoint_idx < self.waypoints.len() {
            let active = self.waypoints[self.waypoint_idx];
            let prev = if self.waypoint_idx > 0 {
                self.waypoints[self.waypoint_idx - 1]
            } else {
                self.plan_origin.unwrap_or(center)
            };
            segment_point_clearance(prev, active, center) > MAX_REPLAN_DRIFT
                && !map.segment_clear(
                    center,
                    active,
                    ship_radius + PATH_CLEAR_MARGIN,
                )
        } else {
            true
        };

        if target_changed
            || self.waypoints.is_empty()
            || self.waypoint_idx >= self.waypoints.len()
            || self.steps_since_plan >= REPLAN_INTERVAL
            || drifted
        {
            self.waypoints = map.plan_path(center, target, ship_radius);
            self.waypoint_idx = 0;
            self.steps_since_plan = 0;
            self.last_target = Some(target);
            self.plan_origin = Some(center);
        } else {
            self.steps_since_plan += 1;
        }

        while self.waypoint_idx + 1 < self.waypoints.len() {
            let current = self.waypoints[self.waypoint_idx];
            let next = self.waypoints[self.waypoint_idx + 1];
            let clear_to_next = map.segment_clear(
                center,
                next,
                ship_radius + PATH_CLEAR_MARGIN,
            );
            let reached_current = torus_distance(center, current)
                < (ship_radius * 0.6).max(0.018);
            if clear_to_next || reached_current {
                self.waypoint_idx += 1;
            } else {
                break;
            }
        }
    }
}

fn next_star_after(world: &World, goal: [f64; 2]) -> Option<[f64; 2]> {
    let mut goal_pos: Option<[f64; 2]> = None;
    let mut goal_dist = f64::INFINITY;
    let mut count = 0usize;

    for particle in particles(world) {
        if particle.kind == Kind::Unlighted {
            count += 1;
            let pos = [f64::from(particle.p.x), f64::from(particle.p.y)];
            let d = torus_distance(pos, goal);
            if d < goal_dist {
                goal_dist = d;
                goal_pos = Some(pos);
            }
        }
    }

    if count < 2 {
        return None;
    }

    let skip = goal_pos?;
    let mut best: Option<(f64, [f64; 2])> = None;
    for particle in particles(world) {
        if particle.kind == Kind::Unlighted {
            let pos = [f64::from(particle.p.x), f64::from(particle.p.y)];
            if points_equal(pos, skip) {
                continue;
            }
            let d = torus_distance(goal, pos);
            if best.is_none_or(|(best_d, _)| d < best_d) {
                best = Some((d, pos));
            }
        }
    }

    best.map(|(_, pos)| pos)
}


#[derive(Clone, Copy)]
struct FinalStar {
    dist: f64,
    t_cpa: f64,
    miss: f64,
}

fn final_star_info(
    to_goal: [f64; 2],
    vel: [f64; 2],
    speed_sq: f64,
    is_final: bool,
) -> Option<FinalStar> {
    is_final.then(|| {
        let dist = norm(to_goal);
        let (t_cpa, miss) = if speed_sq > 1e-10 {
            let t = dot(to_goal, vel) / speed_sq;
            let m = norm([to_goal[0] - vel[0] * t, to_goal[1] - vel[1] * t]);
            (t, m)
        } else {
            (f64::INFINITY, f64::INFINITY)
        };
        FinalStar { dist, t_cpa, miss }
    })
}


pub(super) fn shortest_route(
    start: [f64; 2],
    stars: &[[f64; 2]],
) -> (f64, Vec<usize>) {
    let n = stars.len();
    if n == 0 {
        return (0.0, Vec::new());
    }
    if n <= HELD_KARP_MAX_STARS {
        held_karp_route(start, stars)
    } else {
        two_opt_route(start, stars)
    }
}

fn held_karp_route(start: [f64; 2], stars: &[[f64; 2]]) -> (f64, Vec<usize>) {
    let n = stars.len();
    let states = 1usize << n;
    let mut dists = vec![0.0_f64; n * n];
    for i in 0..n {
        for j in 0..n {
            dists[i * n + j] = torus_distance(stars[i], stars[j]);
        }
    }

    let mut dp = vec![f64::INFINITY; states * n];
    let mut parent = vec![usize::MAX; states * n];

    for i in 0..n {
        dp[(1usize << i) * n + i] = torus_distance(start, stars[i]);
    }

    for mask in 1..states {
        for last in 0..n {
            if mask & (1usize << last) == 0 {
                continue;
            }
            let base_cost = dp[mask * n + last];
            if !base_cost.is_finite() {
                continue;
            }
            for next in 0..n {
                if mask & (1usize << next) != 0 {
                    continue;
                }
                let next_mask = mask | (1usize << next);
                let idx = next_mask * n + next;
                let cost = base_cost + dists[last * n + next];
                if cost < dp[idx] {
                    dp[idx] = cost;
                    parent[idx] = last;
                }
            }
        }
    }

    let full = states - 1;
    let mut best_last = 0;
    let mut best_cost = f64::INFINITY;
    for last in 0..n {
        let cost = dp[full * n + last];
        if cost < best_cost {
            best_cost = cost;
            best_last = last;
        }
    }

    let mut route = Vec::with_capacity(n);
    let mut mask = full;
    let mut current = best_last;
    while current != usize::MAX {
        route.push(current);
        let prev = parent[mask * n + current];
        mask &= !(1usize << current);
        current = prev;
    }
    route.reverse();

    (best_cost, route)
}

fn two_opt_route(start: [f64; 2], stars: &[[f64; 2]]) -> (f64, Vec<usize>) {
    let n = stars.len();
    let mut remaining: Vec<usize> = (0..n).collect();
    let mut route = Vec::with_capacity(n);
    let mut current = start;

    while !remaining.is_empty() {
        let mut best_pos = 0;
        let mut best_dist = f64::INFINITY;
        for (pos, &idx) in remaining.iter().enumerate() {
            let d = torus_distance(current, stars[idx]);
            if d < best_dist {
                best_dist = d;
                best_pos = pos;
            }
        }
        let next = remaining.swap_remove(best_pos);
        current = stars[next];
        route.push(next);
    }

    let mut improved = true;
    while improved {
        improved = false;
        for i in 0..n {
            for j in (i + 1)..n {
                let prev = if i == 0 { start } else { stars[route[i - 1]] };
                let a = stars[route[i]];
                let b = stars[route[j]];
                let before = torus_distance(prev, a)
                    + if j + 1 < n {
                        torus_distance(b, stars[route[j + 1]])
                    } else {
                        0.0
                    };
                let after = torus_distance(prev, b)
                    + if j + 1 < n {
                        torus_distance(a, stars[route[j + 1]])
                    } else {
                        0.0
                    };
                if after + 1e-12 < before {
                    route[i..=j].reverse();
                    improved = true;
                }
            }
        }
    }

    let mut total = 0.0;
    let mut pos = start;
    for &idx in &route {
        total += torus_distance(pos, stars[idx]);
        pos = stars[idx];
    }
    (total, route)
}

struct Kinematics {
    center: [f64; 2],
    vel: [f64; 2],
    fwd: [f64; 2],
    omega: f64,
    a_max: f64,
    alpha: [f64; 2],
    t_flip: f64,
}

impl Kinematics {
    fn from_world(world: &World, blueprint: &ShipBlueprint) -> Self {
        let ship = &particles(world)[..blueprint.parts.len()];
        let n = ship.len() as f64;
        let anchor = [f64::from(ship[0].p.x), f64::from(ship[0].p.y)];

        let mut rel = Vec::with_capacity(ship.len());
        let mut rel_mean = [0.0; 2];
        let mut vel = [0.0; 2];

        for particle in ship {
            let pos = [f64::from(particle.p.x), f64::from(particle.p.y)];
            let r = torus_vec(anchor, pos);
            rel_mean[0] += r[0] / n;
            rel_mean[1] += r[1] / n;
            rel.push(r);

            vel[0] += f64::from(particle.p.x - particle.pp.x) / n;
            vel[1] += f64::from(particle.p.y - particle.pp.y) / n;
        }

        let center = [
            wrap_unit(anchor[0] + rel_mean[0]),
            wrap_unit(anchor[1] + rel_mean[1]),
        ];

        let mut r_centered = Vec::with_capacity(ship.len());
        let mut inertia = 0.0;
        let mut angular_momentum = 0.0;

        for (index, particle) in ship.iter().enumerate() {
            let r = [rel[index][0] - rel_mean[0], rel[index][1] - rel_mean[1]];
            let v_rel = [
                f64::from(particle.p.x - particle.pp.x) - vel[0],
                f64::from(particle.p.y - particle.pp.y) - vel[1],
            ];
            inertia += dot(r, r);
            angular_momentum += cross(r, v_rel);
            r_centered.push(r);
        }
        inertia = inertia.max(1e-9);
        let omega = angular_momentum / inertia;

        let mut f = [[0.0; 2]; 2];
        for side in 0..2 {
            let idx = blueprint.boosters[side];
            let particle = &ship[idx as usize];
            let raw = [
                -f64::from(particle.direction.x),
                -f64::from(particle.direction.y),
            ];
            let dir = normalize(raw).unwrap_or_else(|| {
                let mut sum = [0.0; 2];
                for &(a, b) in &blueprint.links {
                    let dx = torus_delta(
                        f64::from(ship[b as usize].p.x)
                            - f64::from(ship[a as usize].p.x),
                    );
                    let dy = torus_delta(
                        f64::from(ship[b as usize].p.y)
                            - f64::from(ship[a as usize].p.y),
                    );
                    if a == idx {
                        sum[0] += dx;
                        sum[1] += dy;
                    } else if b == idx {
                        sum[0] -= dx;
                        sum[1] -= dy;
                    }
                }
                normalize(sum).unwrap_or([0.0, 1.0])
            });
            f[side] = [dir[0] * THRUST, dir[1] * THRUST];
        }

        let a_total = [(f[0][0] + f[1][0]) / n, (f[0][1] + f[1][1]) / n];
        let a_max = norm(a_total).max(1e-9);

        let fwd = normalize(a_total).unwrap_or_else(|| {
            let mut sum = [0.0; 2];
            for &idx in &blueprint.headlights {
                let r = r_centered[idx];
                sum[0] += r[0] / blueprint.headlights.len() as f64;
                sum[1] += r[1] / blueprint.headlights.len() as f64;
            }
            for idx in blueprint.boosters {
                let r = r_centered[idx as usize];
                sum[0] -= r[0] * 0.5;
                sum[1] -= r[1] * 0.5;
            }
            normalize(sum).unwrap_or([0.0, 1.0])
        });

        let alpha = [
            cross(r_centered[blueprint.boosters[0] as usize], f[0]) / inertia,
            cross(r_centered[blueprint.boosters[1] as usize], f[1]) / inertia,
        ];
        let turn_alpha = alpha[0].abs().min(alpha[1].abs()).max(1e-9);
        let t_flip = 2.0 * (PI / turn_alpha).sqrt();

        Self {
            center,
            vel,
            fwd,
            omega,
            a_max,
            alpha,
            t_flip,
        }
    }
}

fn approach_speed_cap(
    kin: &Kinematics,
    u: [f64; 2],
    goal: [f64; 2],
    dist: f64,
    next_star: Option<[f64; 2]>,
    ship_radius: f64,
) -> Option<f64> {
    let next = next_star?;
    let u_next = normalize(torus_vec(goal, next))?;
    let turn_severity = (1.0 - dot(u, u_next)).max(0.0);
    if turn_severity < 0.2 {
        return None;
    }

    let turn_radius = (ship_radius * 2.5).max(0.065);
    let v_corner = (kin.a_max * turn_radius / turn_severity).sqrt();
    let a_brake = kin.a_max * 0.85;
    let t_brake = kin.t_flip * (turn_severity * 0.5).clamp(0.25, 1.0).sqrt();
    let a_t = a_brake * t_brake;
    let disc = (a_t * a_t + v_corner * v_corner + 2.0 * a_brake * dist).max(0.0);
    let v_safe = disc.sqrt() - a_t;
    Some(v_safe.max(v_corner))
}

fn attitude_command(
    kin: &Kinematics,
    a_des: [f64; 2],
    want_thrust: bool,
    tight: bool,
) -> [bool; 2] {
    let e = cross(kin.fwd, a_des).atan2(dot(kin.fwd, a_des));
    let (pos_idx, pos_alpha, neg_idx, neg_alpha) =
        if kin.alpha[0] >= kin.alpha[1] {
            (0usize, kin.alpha[0].max(1e-9), 1usize, (-kin.alpha[1]).max(1e-9))
        } else {
            (1usize, kin.alpha[1].max(1e-9), 0usize, (-kin.alpha[0]).max(1e-9))
        };

    let alpha_step = 0.5 * (pos_alpha + neg_alpha);
    let align_deadband = if tight { 0.08 } else { 0.12 };
    let omega_deadband = if tight {
        alpha_step * 2.0
    } else {
        alpha_step * 2.5
    };

    if e.abs() < align_deadband && kin.omega.abs() < omega_deadband {
        return [want_thrust, want_thrust];
    }

    let brake_alpha = if e >= 0.0 { neg_alpha } else { pos_alpha };
    let omega_des_mag = ((2.0 * brake_alpha * TURN_MARGIN * e.abs()
        + 0.25 * brake_alpha * brake_alpha)
        .sqrt()
        - 0.5 * brake_alpha)
        .max(0.0);

    let thrust_window = if tight { 0.14 } else { 0.22 };
    if want_thrust
        && e.abs() < thrust_window
        && e * kin.omega > 0.0
        && kin.omega.abs() <= omega_des_mag
    {
        return [true, true];
    }

    let omega_des = if e >= 0.0 {
        omega_des_mag
    } else {
        -omega_des_mag
    };
    let omega_err = omega_des - kin.omega;

    let mut command = [false, false];
    let secondary_window = if tight { 0.08 } else { 0.14 };
    if want_thrust
        && e.abs() < secondary_window
        && omega_err.abs() < omega_deadband * 0.75
    {
        return [true, true];
    }

    if omega_err > 0.0 {
        command[pos_idx] = true;
    } else {
        command[neg_idx] = true;
    }
    command
}

struct ObstacleMap {
    asteroids: Vec<([f64; 2], f64)>,
    clearance: Vec<f64>,
}

impl ObstacleMap {
    fn build(asteroids: Vec<([f64; 2], f64)>) -> Self {
        let mut clearance = vec![f64::INFINITY; GRID_SIZE * GRID_SIZE];
        let grid_f = GRID_SIZE as f64;
        let grid_i = GRID_SIZE as isize;
        let reach = 0.2;

        for &(pos, radius) in &asteroids {
            let span = (((radius + reach) * grid_f).ceil() as isize + 1)
                .min(grid_i / 2);
            let cx = (wrap_unit(pos[0]) * grid_f).floor() as isize;
            let cy = (wrap_unit(pos[1]) * grid_f).floor() as isize;

            for dy in -span..=span {
                let y = (cy + dy).rem_euclid(grid_i) as usize;
                for dx in -span..=span {
                    let x = (cx + dx).rem_euclid(grid_i) as usize;
                    let idx = y * GRID_SIZE + x;
                    let dist = torus_distance(cell_center(idx), pos) - radius;
                    if dist < clearance[idx] {
                        clearance[idx] = dist;
                    }
                }
            }
        }

        Self {
            asteroids,
            clearance,
        }
    }

    fn matches(&self, asteroids: &[([f64; 2], f64)]) -> bool {
        self.asteroids.len() == asteroids.len()
            && self
                .asteroids
                .iter()
                .zip(asteroids)
                .all(|(a, b)| {
                    points_equal(a.0, b.0) && a.1.to_bits() == b.1.to_bits()
                })
    }

    fn segment_clear(
        &self,
        a: [f64; 2],
        b: [f64; 2],
        min_clearance: f64,
    ) -> bool {
        self.asteroids.iter().all(|&(center, radius)| {
            segment_point_clearance(a, b, center) >= radius + min_clearance
        })
    }

    fn plan_path(
        &self,
        start: [f64; 2],
        target: [f64; 2],
        ship_radius: f64,
    ) -> Vec<[f64; 2]> {
        let strict_clear = ship_radius + PATH_CLEAR_MARGIN;
        if self.segment_clear(start, target, strict_clear) {
            return vec![target];
        }

        for min_clearance in [strict_clear, ship_radius, 0.0] {
            if let Some(raw) = self.astar(start, target, min_clearance) {
                let smooth = self.smooth_path(start, &raw, min_clearance);
                if !smooth.is_empty() {
                    return smooth;
                }
            }
        }

        vec![target]
    }

    fn astar(
        &self,
        start: [f64; 2],
        target: [f64; 2],
        min_clearance: f64,
    ) -> Option<Vec<[f64; 2]>> {
        let start_idx = cell_index(start);
        let goal_idx = cell_index(target);
        if start_idx == goal_idx {
            return Some(vec![target]);
        }

        let total_cells = GRID_SIZE * GRID_SIZE;
        let cell = 1.0 / GRID_SIZE as f64;
        let grid_i = GRID_SIZE as isize;
        let soft = min_clearance + SOFT_MARGIN;

        let mut g_score = vec![f64::INFINITY; total_cells];
        let mut came_from = vec![usize::MAX; total_cells];
        let mut heap = BinaryHeap::new();

        g_score[start_idx] = 0.0;
        heap.push(QueueNode {
            f: torus_distance(start, target),
            g: 0.0,
            idx: start_idx,
        });

        while let Some(node) = heap.pop() {
            if node.idx == goal_idx {
                let mut path = vec![target];
                let mut cursor = came_from[goal_idx];
                while cursor != usize::MAX && cursor != start_idx {
                    path.push(cell_center(cursor));
                    cursor = came_from[cursor];
                }
                path.reverse();
                return Some(path);
            }
            if node.g > g_score[node.idx] + 1e-12 {
                continue;
            }

            let ux = node.idx % GRID_SIZE;
            let uy = node.idx / GRID_SIZE;
            let current_clear = self.clearance[node.idx];
            let escaping = current_clear < min_clearance;

            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = (ux as isize + dx).rem_euclid(grid_i) as usize;
                    let ny = (uy as isize + dy).rem_euclid(grid_i) as usize;
                    let next = ny * GRID_SIZE + nx;
                    let next_clear = self.clearance[next];

                    let allowed = next == goal_idx
                        || next_clear >= min_clearance
                        || (escaping && next_clear >= current_clear);
                    if !allowed {
                        continue;
                    }

                    if dx != 0 && dy != 0 && !escaping {
                        let side_x = uy * GRID_SIZE + nx;
                        let side_y = ny * GRID_SIZE + ux;
                        let side_x_ok = side_x == goal_idx
                            || self.clearance[side_x] >= min_clearance;
                        let side_y_ok = side_y == goal_idx
                            || self.clearance[side_y] >= min_clearance;
                        if !side_x_ok || !side_y_ok {
                            continue;
                        }
                    }

                    let step_len = if dx != 0 && dy != 0 {
                        cell * std::f64::consts::SQRT_2
                    } else {
                        cell
                    };
                    let penalty = if next == goal_idx || next_clear >= soft {
                        1.0
                    } else {
                        let ratio =
                            ((soft - next_clear) / SOFT_MARGIN).clamp(0.0, 1.0);
                        1.0 + 5.0 * ratio * ratio
                    };
                    let tentative_g = node.g + step_len * penalty;
                    if tentative_g + 1e-12 < g_score[next] {
                        came_from[next] = node.idx;
                        g_score[next] = tentative_g;
                        let h = if next == goal_idx {
                            0.0
                        } else {
                            torus_distance(cell_center(next), target)
                        };
                        heap.push(QueueNode {
                            f: tentative_g + h,
                            g: tentative_g,
                            idx: next,
                        });
                    }
                }
            }
        }

        None
    }

    fn smooth_path(
        &self,
        start: [f64; 2],
        raw: &[[f64; 2]],
        min_clearance: f64,
    ) -> Vec<[f64; 2]> {
        let mut result = Vec::new();
        let mut anchor = start;
        let mut index = 0;

        while index < raw.len() {
            let mut next = index;
            for candidate in (index + 1..raw.len()).rev() {
                if self.segment_clear(anchor, raw[candidate], min_clearance) {
                    next = candidate;
                    break;
                }
            }
            let point = raw[next];
            result.push(point);
            anchor = point;
            index = next + 1;
        }

        result
    }

    fn avoidance_vector(
        &self,
        kin: &Kinematics,
        ship_radius: f64,
        goal: [f64; 2],
        is_final: bool,
    ) -> Option<[f64; 2]> {
        let to_goal = torus_vec(kin.center, goal);
        let speed_sq = dot(kin.vel, kin.vel);
        let final_info = final_star_info(to_goal, kin.vel, speed_sq, is_final);

        if let Some(dir) =
            self.contact_escape(kin, ship_radius, to_goal, final_info)
        {
            return Some(dir);
        }

        if speed_sq < 1e-10 {
            return None;
        }

        let threat =
            self.nearest_threat(kin, ship_radius, speed_sq, final_info)?;
        self.cluster_escape(kin, ship_radius, to_goal, threat)
    }

    fn contact_escape(
        &self,
        kin: &Kinematics,
        ship_radius: f64,
        to_goal: [f64; 2],
        final_info: Option<FinalStar>,
    ) -> Option<[f64; 2]> {
        let hit_radius = final_hit_radius(ship_radius);
        let contact_pad = ship_radius * 1.04;
        let mut escape = [0.0; 2];
        let mut escape_any = false;

        for &(center, radius) in &self.asteroids {
            let rel = torus_vec(kin.center, center);
            let obs_dist = norm(rel);
            let threshold = radius + contact_pad;
            if obs_dist >= threshold {
                continue;
            }
            if let Some(star) = final_info
                && star.t_cpa > 0.0
                && star.miss < hit_radius
                && star.dist + ship_radius * 0.5 < obs_dist - radius
            {
                continue;
            }
            let weight = (threshold - obs_dist) / ship_radius.max(1e-6);
            if obs_dist > 1e-9 {
                escape[0] -= rel[0] / obs_dist * weight;
                escape[1] -= rel[1] / obs_dist * weight;
            } else if let Some(away) = normalize(to_goal) {
                escape[0] += away[0] * weight;
                escape[1] += away[1] * weight;
            }
            escape_any = true;
        }

        escape_any.then(|| normalize(escape)).flatten()
    }

    fn nearest_threat(
        &self,
        kin: &Kinematics,
        ship_radius: f64,
        speed_sq: f64,
        final_info: Option<FinalStar>,
    ) -> Option<([f64; 2], f64)> {
        let speed = speed_sq.sqrt();
        let brake_horizon = speed / kin.a_max + kin.t_flip;
        let dodge_horizon =
            (2.0 * ship_radius * 2.5 / kin.a_max).sqrt() + kin.t_flip * 0.75;
        let max_horizon = brake_horizon.min(dodge_horizon);
        let hit_radius = final_hit_radius(ship_radius);
        let mut best_t = f64::INFINITY;
        let mut best = None;

        for &(center, radius) in &self.asteroids {
            let rel = torus_vec(kin.center, center);
            let obs_dist = norm(rel);
            let t_cpa = dot(rel, kin.vel) / speed_sq;
            if t_cpa <= 0.0 || t_cpa > max_horizon {
                continue;
            }
            if let Some(star) = final_info
                && star.t_cpa > 0.0
                && star.t_cpa < t_cpa
                && star.miss < hit_radius
                && star.dist + ship_radius * 0.5 < obs_dist - radius
            {
                continue;
            }
            let miss = [
                rel[0] - kin.vel[0] * t_cpa,
                rel[1] - kin.vel[1] * t_cpa,
            ];
            let safe_dist = radius + ship_radius * 1.12;
            if norm(miss) < safe_dist && t_cpa < best_t {
                best_t = t_cpa;
                best = Some((rel, radius));
            }
        }

        best
    }

    fn cluster_escape(
        &self,
        kin: &Kinematics,
        ship_radius: f64,
        to_goal: [f64; 2],
        threat: ([f64; 2], f64),
    ) -> Option<[f64; 2]> {
        let (best_rel, best_radius) = threat;
        let speed_sq = dot(kin.vel, kin.vel);
        let speed = speed_sq.sqrt();
        let cluster_radius_sq = (best_radius * 3.5) * (best_radius * 3.5);
        let mut cluster_members = Vec::new();
        let mut cluster_sum = [0.0; 2];

        for &(center, radius) in &self.asteroids {
            let rel = torus_vec(kin.center, center);
            let dx = rel[0] - best_rel[0];
            let dy = rel[1] - best_rel[1];
            if dx * dx + dy * dy <= cluster_radius_sq {
                cluster_sum[0] += rel[0];
                cluster_sum[1] += rel[1];
                cluster_members.push((rel, radius));
            }
        }

        let (cluster_rel, cluster_extent) = if cluster_members.is_empty() {
            (best_rel, best_radius)
        } else {
            let count = cluster_members.len() as f64;
            let centroid = [cluster_sum[0] / count, cluster_sum[1] / count];
            let extent = cluster_members
                .into_iter()
                .map(|(rel, radius)| {
                    norm([rel[0] - centroid[0], rel[1] - centroid[1]]) + radius
                })
                .fold(best_radius, f64::max);
            (centroid, extent)
        };

        let t_cpa = (dot(cluster_rel, kin.vel) / speed_sq).max(0.0);
        let miss = [
            cluster_rel[0] - kin.vel[0] * t_cpa,
            cluster_rel[1] - kin.vel[1] * t_cpa,
        ];
        let miss_dist = norm(miss);
        let safe_dist = cluster_extent + ship_radius * 1.12;
        let away = if miss_dist > cluster_extent * 0.25 {
            [-miss[0] / miss_dist, -miss[1] / miss_dist]
        } else {
            let perp = [-kin.vel[1] / speed, kin.vel[0] / speed];
            if dot(perp, to_goal) >= 0.0 {
                perp
            } else {
                [-perp[0], -perp[1]]
            }
        };

        let slow_speed = kin.a_max * kin.t_flip * 0.5;
        let lateral_need = (safe_dist - miss_dist).max(0.0);
        let away_angle =
            cross(kin.fwd, away).atan2(dot(kin.fwd, away)).abs();
        let t_turn = kin.t_flip * (away_angle / PI).sqrt();
        let eff_t = (t_cpa - t_turn * 0.5).max(0.0);
        let lateral_cap = 0.5 * kin.a_max * eff_t * eff_t;
        let retro_weight = if speed < slow_speed && lateral_need <= lateral_cap {
            0.0
        } else if lateral_cap > 1e-12 {
            (lateral_need / lateral_cap).clamp(0.0, 0.85)
        } else {
            0.85
        };

        let retro = [-kin.vel[0] / speed, -kin.vel[1] / speed];
        let blend = [
            away[0] + retro[0] * retro_weight,
            away[1] + retro[1] * retro_weight,
        ];
        normalize(blend).or(Some(away))
    }
}

struct QueueNode {
    f: f64,
    g: f64,
    idx: usize,
}

impl PartialEq for QueueNode {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for QueueNode {}

impl PartialOrd for QueueNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueueNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .total_cmp(&self.f)
            .then_with(|| self.g.total_cmp(&other.g))
            .then_with(|| self.idx.cmp(&other.idx))
    }
}

fn cell_index(pos: [f64; 2]) -> usize {
    let x = ((wrap_unit(pos[0]) * GRID_SIZE as f64).floor() as usize)
        .min(GRID_SIZE - 1);
    let y = ((wrap_unit(pos[1]) * GRID_SIZE as f64).floor() as usize)
        .min(GRID_SIZE - 1);
    y * GRID_SIZE + x
}

fn cell_center(idx: usize) -> [f64; 2] {
    let x = idx % GRID_SIZE;
    let y = idx / GRID_SIZE;
    [
        (x as f64 + 0.5) / GRID_SIZE as f64,
        (y as f64 + 0.5) / GRID_SIZE as f64,
    ]
}

fn wrap_unit(value: f64) -> f64 {
    value.rem_euclid(1.0)
}

fn torus_vec(from: [f64; 2], to: [f64; 2]) -> [f64; 2] {
    [torus_delta(to[0] - from[0]), torus_delta(to[1] - from[1])]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn norm(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

fn normalize(a: [f64; 2]) -> Option<[f64; 2]> {
    let len = norm(a);
    if len < 1e-12 {
        None
    } else {
        Some([a[0] / len, a[1] / len])
    }
}

fn points_equal(a: [f64; 2], b: [f64; 2]) -> bool {
    a[0].to_bits() == b[0].to_bits() && a[1].to_bits() == b[1].to_bits()
}

fn segment_point_clearance(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    let ab = torus_vec(a, b);
    let ab_sq = dot(ab, ab);
    if ab_sq < 1e-12 {
        return torus_distance(a, p);
    }
    let ap_base = torus_vec(a, p);
    let mut best_sq = f64::INFINITY;
    for oy in [-1.0, 0.0, 1.0] {
        for ox in [-1.0, 0.0, 1.0] {
            let ap = [ap_base[0] + ox, ap_base[1] + oy];
            let t = (dot(ap, ab) / ab_sq).clamp(0.0, 1.0);
            let dx = ap[0] - ab[0] * t;
            let dy = ap[1] - ab[1] * t;
            let d_sq = dx * dx + dy * dy;
            if d_sq < best_sq {
                best_sq = d_sq;
            }
        }
    }
    best_sq.sqrt()
}

enum Guidance {
    Direct([bool; 2]),
    Steer { accel: [f64; 2], thrust: bool },
}

fn final_guidance(
    kin: &Kinematics,
    map: &ObstacleMap,
    goal: [f64; 2],
    next_star: Option<[f64; 2]>,
    ship_radius: f64,
) -> Guidance {
    let to_goal = torus_vec(kin.center, goal);
    let dist = norm(to_goal);
    if dist < 1e-9 {
        return Guidance::Direct([false, false]);
    }
    let u = [to_goal[0] / dist, to_goal[1] / dist];
    let v_par = dot(kin.vel, u);
    let speed_sq = dot(kin.vel, kin.vel);
    let hit_radius = final_hit_radius(ship_radius);
    let v_cap = approach_speed_cap(kin, u, goal, dist, next_star, ship_radius);

    if speed_sq > 1e-10 && v_par > 0.0 {
        let t_cpa = dot(to_goal, kin.vel) / speed_sq;
        let miss_vec = [
            to_goal[0] - kin.vel[0] * t_cpa,
            to_goal[1] - kin.vel[1] * t_cpa,
        ];
        let miss = norm(miss_vec);

        if t_cpa > 0.0
            && miss < hit_radius
            && dist < ship_radius * 4.5
            && t_cpa < kin.t_flip * 1.5
            && map.segment_clear(kin.center, goal, ship_radius)
        {
            let angle = cross(u, kin.fwd).atan2(dot(u, kin.fwd));
            let max_angle = angle
                .abs()
                .max((angle + kin.omega * t_cpa).abs())
                .min(PI * 0.5);
            let perp_push = 0.5 * kin.a_max * max_angle.sin() * t_cpa * t_cpa;
            let may_thrust = v_cap.is_none_or(|cap| v_par <= cap);
            return if may_thrust
                && dot(kin.fwd, u) > 0.92
                && miss + perp_push < hit_radius
            {
                Guidance::Direct([true, true])
            } else {
                Guidance::Direct([false, false])
            };
        }

        if t_cpa > 0.0 {
            let excess = (miss - hit_radius * 0.4).max(0.0);
            let (a_lat, m_hat) = if excess == 0.0 {
                (0.0, [0.0, 0.0])
            } else {
                let m_hat = [miss_vec[0] / miss, miss_vec[1] / miss];
                let angle_m = cross(kin.fwd, m_hat)
                    .atan2(dot(kin.fwd, m_hat))
                    .abs();
                let t_turn = kin.t_flip * (angle_m / PI).sqrt();
                let t_eff = t_cpa - t_turn * 0.5;
                let a_req = if t_eff > 0.0 {
                    2.0 * excess / (t_eff * t_eff)
                } else {
                    f64::INFINITY
                };
                if a_req <= kin.a_max * 0.95 {
                    ((a_req * 1.15).min(kin.a_max), m_hat)
                } else {
                    let speed = speed_sq.sqrt();
                    return Guidance::Steer {
                        accel: [-kin.vel[0] / speed, -kin.vel[1] / speed],
                        thrust: true,
                    };
                }
            };

            let a_par_budget = (kin.a_max * kin.a_max - a_lat * a_lat)
                .max(0.0)
                .sqrt()
                * (1.0 - a_lat / kin.a_max).max(0.0);
            let (a_par_raw, thrust) = match v_cap {
                Some(cap) => {
                    let diff = cap - v_par;
                    if a_lat == 0.0 && diff.abs() < kin.a_max * 2.0 {
                        (0.0, false)
                    } else {
                        ((diff / 20.0).clamp(-kin.a_max, kin.a_max), true)
                    }
                }
                None => (kin.a_max, true),
            };
            let a_par = a_par_raw.clamp(-a_par_budget, a_par_budget);
            let accel = [
                m_hat[0] * a_lat + u[0] * a_par,
                m_hat[1] * a_lat + u[1] * a_par,
            ];
            let fallback = if a_par_raw < 0.0 {
                [-u[0], -u[1]]
            } else {
                u
            };
            return Guidance::Steer {
                accel: normalize(accel).unwrap_or(fallback),
                thrust,
            };
        }
    }

    let a_brake = kin.a_max * 0.85;
    let a_t = a_brake * kin.t_flip * 0.5;
    let v_target = v_cap
        .unwrap_or_else(|| (a_t * a_t + 2.0 * a_brake * dist).max(0.0).sqrt() - a_t);
    let dv = [u[0] * v_target - kin.vel[0], u[1] * v_target - kin.vel[1]];

    Guidance::Steer {
        accel: normalize(dv).unwrap_or(u),
        thrust: true,
    }
}

fn cruise_guidance(
    kin: &Kinematics,
    goal: [f64; 2],
    next_goal: [f64; 2],
    ship_radius: f64,
) -> Option<([f64; 2], bool)> {
    let to_goal = torus_vec(kin.center, goal);
    let dist = norm(to_goal);
    if dist < 1e-9 {
        return None;
    }
    let u = [to_goal[0] / dist, to_goal[1] / dist];
    let speed = norm(kin.vel);

    let u_next = normalize(torus_vec(goal, next_goal)).unwrap_or(u);
    let turn_cos = dot(u, u_next);
    let turn_severity = (1.0 - turn_cos).max(0.0);
    let cruise_cap = (kin.a_max * kin.t_flip * 2.0).max(0.0035);
    let v_corner = if turn_severity < 0.08 {
        cruise_cap
    } else {
        let turn_radius = (ship_radius * 2.5).max(0.065);
        (kin.a_max * turn_radius / turn_severity)
            .sqrt()
            .min(cruise_cap)
    };

    let a_brake = kin.a_max * 0.85;
    let t_brake = kin.t_flip * (turn_severity * 0.5).clamp(0.25, 1.0).sqrt();
    let a_t = a_brake * t_brake;
    let disc =
        (a_t * a_t + v_corner * v_corner + 2.0 * a_brake * dist).max(0.0);
    let v_safe = disc.sqrt() - a_t;
    let v_des_mag = v_safe.max(v_corner).min(cruise_cap);
    let dv = [
        u[0] * v_des_mag - kin.vel[0],
        u[1] * v_des_mag - kin.vel[1],
    ];
    let thrust = norm(dv) > kin.a_max * 0.5 || speed < v_des_mag;
    Some((normalize(dv).unwrap_or(u), thrust))
}