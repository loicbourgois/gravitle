use super::maths::{torus_delta, torus_distance};
use super::{Asteroid, Kind, ShipBlueprint, World, particles};
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::f64::consts::PI;

const THRUST: f64 = 0.0001;
const GRID_SIZE: usize = 64;
const SOFT_MARGIN: f64 = 0.045;
const TURN_MARGIN: f64 = 0.85;
const REPLAN_INTERVAL: u32 = 45;
const MAX_REPLAN_DRIFT: f64 = 0.05;
const HELD_KARP_MAX_STARS: usize = 12;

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
        let final_goal = is_final.then_some(goal);

        if let Some(avoid_dir) =
            map.avoidance_vector(&kin, ship_radius, final_goal)
        {
            return attitude_command(
                &kin,
                avoid_dir,
                true,
                false,
                dist_to_goal,
                ship_radius,
            );
        }

        if is_final {
            match final_guidance(&kin, map, goal, ship_radius) {
                Guidance::Direct(cmd) => cmd,
                Guidance::Steer { accel, thrust } => attitude_command(
                    &kin,
                    accel,
                    thrust,
                    true,
                    dist_to_goal,
                    ship_radius,
                ),
            }
        } else if let Some((accel, thrust)) =
            cruise_guidance(&kin, goal, next_goal, ship_radius)
        {
            attitude_command(
                &kin,
                accel,
                thrust,
                false,
                dist_to_goal,
                ship_radius,
            )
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
                && !map.segment_clear(center, active, ship_radius + 0.008)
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
            let reach_radius = (ship_radius * 1.6).max(0.035);
            if torus_distance(center, current) < reach_radius
                || map.segment_clear(center, next, ship_radius + 0.008)
            {
                self.waypoint_idx += 1;
            } else {
                break;
            }
        }
    }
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

fn attitude_command(
    kin: &Kinematics,
    a_des: [f64; 2],
    want_thrust: bool,
    is_final: bool,
    dist: f64,
    ship_radius: f64,
) -> [bool; 2] {
    let e = cross(kin.fwd, a_des).atan2(dot(kin.fwd, a_des));
    let (pos_idx, pos_alpha, neg_idx, neg_alpha) =
        if kin.alpha[0] >= kin.alpha[1] {
            (0usize, kin.alpha[0].max(1e-9), 1usize, (-kin.alpha[1]).max(1e-9))
        } else {
            (1usize, kin.alpha[1].max(1e-9), 0usize, (-kin.alpha[0]).max(1e-9))
        };

    let alpha_step = 0.5 * (pos_alpha + neg_alpha);
    let align_deadband = if is_final && dist < ship_radius * 5.0 {
        0.08
    } else {
        0.04
    };
    let omega_deadband = alpha_step * 2.0;

    if e.abs() < align_deadband && kin.omega.abs() < omega_deadband {
        return [want_thrust, want_thrust];
    }

    let brake_alpha = if e >= 0.0 { neg_alpha } else { pos_alpha };
    let omega_des_mag = (2.0 * brake_alpha * TURN_MARGIN * e.abs()).sqrt();

    if want_thrust
        && e.abs() < 0.12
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
    if want_thrust && e.abs() < 0.10 && omega_err.abs() < omega_deadband * 0.75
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
        if !asteroids.is_empty() {
            for y in 0..GRID_SIZE {
                let cy = (y as f64 + 0.5) / GRID_SIZE as f64;
                for x in 0..GRID_SIZE {
                    let cx = (x as f64 + 0.5) / GRID_SIZE as f64;
                    let mut best = f64::INFINITY;
                    for &(center, radius) in &asteroids {
                        let d = torus_distance([cx, cy], center) - radius;
                        if d < best {
                            best = d;
                        }
                    }
                    clearance[y * GRID_SIZE + x] = best;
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
            && self.asteroids.iter().zip(asteroids.iter()).all(
                |(&(ac, ar), &(bc, br))| {
                    points_equal(ac, bc) && ar.to_bits() == br.to_bits()
                },
            )
    }

    fn segment_clear(
        &self,
        a: [f64; 2],
        b: [f64; 2],
        min_clearance: f64,
    ) -> bool {
        for &(center, radius) in &self.asteroids {
            if segment_point_clearance(a, b, center) - radius < min_clearance {
                return false;
            }
        }
        true
    }

    fn avoidance_vector(
        &self,
        kin: &Kinematics,
        ship_radius: f64,
        final_goal: Option<[f64; 2]>,
    ) -> Option<[f64; 2]> {
        let speed_sq = dot(kin.vel, kin.vel);
        if speed_sq < 1e-10 {
            return None;
        }
        let speed = speed_sq.sqrt();
        let max_horizon = speed / kin.a_max + kin.t_flip;
        let final_hit_radius = ship_radius * 0.6 + 0.005;
        let final_info = final_goal.map(|goal| {
            let to_star = torus_vec(kin.center, goal);
            let star_t_cpa = dot(to_star, kin.vel) / speed_sq;
            let star_miss = norm([
                to_star[0] - kin.vel[0] * star_t_cpa,
                to_star[1] - kin.vel[1] * star_t_cpa,
            ]);
            (norm(to_star), star_t_cpa, star_miss)
        });

        let mut best_t = f64::INFINITY;
        let mut best_dir = None;

        for &(center, radius) in &self.asteroids {
            let rel = torus_vec(kin.center, center);
            let obs_dist = norm(rel);
            let t_cpa = dot(rel, kin.vel) / speed_sq;
            if t_cpa <= 0.0 || t_cpa > max_horizon {
                continue;
            }
            if let Some((star_dist, star_t_cpa, star_miss)) = final_info
                && star_t_cpa > 0.0
                && star_t_cpa < t_cpa
                && star_miss < final_hit_radius
                && star_dist + ship_radius * 0.5 < obs_dist - radius
            {
                continue;
            }
            let miss = [
                rel[0] - kin.vel[0] * t_cpa,
                rel[1] - kin.vel[1] * t_cpa,
            ];
            let miss_dist = norm(miss);
            let safe_dist = radius + ship_radius * 1.25;
            if miss_dist < safe_dist && t_cpa < best_t {
                best_t = t_cpa;
                let away = if miss_dist > 1e-6 {
                    [-miss[0] / miss_dist, -miss[1] / miss_dist]
                } else {
                    [-kin.vel[1] / speed, kin.vel[0] / speed]
                };
                let lateral_need = safe_dist - miss_dist;
                let eff_t = (t_cpa - kin.t_flip * 0.5).max(0.0);
                let lateral_cap = 0.5 * kin.a_max * eff_t * eff_t;
                let retro_weight = if lateral_cap > lateral_need {
                    0.2
                } else {
                    0.85
                };
                let retro = [-kin.vel[0] / speed, -kin.vel[1] / speed];
                let blend = [
                    away[0] + retro[0] * retro_weight,
                    away[1] + retro[1] * retro_weight,
                ];
                best_dir = normalize(blend).or(Some(away));
            }
        }

        best_dir
    }

    fn plan_path(
        &self,
        start: [f64; 2],
        target: [f64; 2],
        ship_radius: f64,
    ) -> Vec<[f64; 2]> {
        let direct_clear = ship_radius + 0.008;
        if self.asteroids.is_empty()
            || self.segment_clear(start, target, direct_clear)
        {
            return vec![target];
        }

        let soft_clear = ship_radius + SOFT_MARGIN;
        let raw = self
            .astar(start, target, ship_radius * 0.90, soft_clear)
            .or_else(|| {
                self.astar(start, target, ship_radius * 0.55, soft_clear)
            });

        let Some(mut points) = raw else {
            return vec![target];
        };

        points.insert(0, start);
        points.push(target);

        let smooth_clear = ship_radius + 0.006;
        let mut smoothed = Vec::new();
        let mut i = 0;
        while i + 1 < points.len() {
            let mut furthest = i + 1;
            for j in (i + 2..points.len()).rev() {
                if self.segment_clear(points[i], points[j], smooth_clear) {
                    furthest = j;
                    break;
                }
            }
            smoothed.push(points[furthest]);
            i = furthest;
        }

        if smoothed.is_empty() {
            vec![target]
        } else {
            smoothed
        }
    }

    fn astar(
        &self,
        start: [f64; 2],
        target: [f64; 2],
        hard_clear: f64,
        soft_clear: f64,
    ) -> Option<Vec<[f64; 2]>> {
        let start_idx = cell_index(start);
        let goal_idx = cell_index(target);
        if start_idx == goal_idx {
            return Some(Vec::new());
        }

        let total = GRID_SIZE * GRID_SIZE;
        let mut g_score = vec![f64::INFINITY; total];
        let mut came_from = vec![usize::MAX; total];
        let mut heap = BinaryHeap::new();

        let goal_pos = cell_center(goal_idx);
        let cell_step = 1.0 / GRID_SIZE as f64;
        let diag_step = cell_step * 2.0_f64.sqrt();
        let margin_span = (soft_clear - hard_clear).max(1e-6);

        g_score[start_idx] = 0.0;
        heap.push(QueueNode {
            f: torus_distance(cell_center(start_idx), goal_pos),
            g: 0.0,
            idx: start_idx,
        });

        let offsets: [(isize, isize, f64); 8] = [
            (-1, 0, cell_step),
            (1, 0, cell_step),
            (0, -1, cell_step),
            (0, 1, cell_step),
            (-1, -1, diag_step),
            (1, -1, diag_step),
            (-1, 1, diag_step),
            (1, 1, diag_step),
        ];

        while let Some(QueueNode {
            idx: current,
            g: popped_g,
            ..
        }) = heap.pop()
        {
            if popped_g > g_score[current] {
                continue;
            }
            if current == goal_idx {
                let mut path = Vec::new();
                let mut cursor = current;
                while cursor != start_idx && cursor != usize::MAX {
                    path.push(cell_center(cursor));
                    cursor = came_from[cursor];
                }
                path.reverse();
                return Some(path);
            }

            let cur_g = g_score[current];
            let cx = (current % GRID_SIZE) as isize;
            let cy = (current / GRID_SIZE) as isize;
            let grid_i = GRID_SIZE as isize;

            for &(dx, dy, step_len) in &offsets {
                let nx = (cx + dx).rem_euclid(grid_i) as usize;
                let ny = (cy + dy).rem_euclid(grid_i) as usize;
                let next = ny * GRID_SIZE + nx;
                let clear = self.clearance[next];

                if next != goal_idx && next != start_idx && clear < hard_clear {
                    continue;
                }

                let penalty = if clear < soft_clear {
                    let deficit = ((soft_clear - clear) / margin_span).max(0.0);
                    1.0 + 3.5 * deficit * deficit
                } else {
                    1.0
                };

                let tentative = cur_g + step_len * penalty;
                if tentative < g_score[next] {
                    g_score[next] = tentative;
                    came_from[next] = current;
                    let h = torus_distance(cell_center(next), goal_pos);
                    heap.push(QueueNode {
                        f: tentative + h,
                        g: tentative,
                        idx: next,
                    });
                }
            }
        }

        None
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
    ship_radius: f64,
) -> Guidance {
    let to_goal = torus_vec(kin.center, goal);
    let dist = norm(to_goal);
    if dist < 1e-9 {
        return Guidance::Direct([false, false]);
    }
    let u = [to_goal[0] / dist, to_goal[1] / dist];
    let v_par = dot(kin.vel, u);
    let v_perp = [kin.vel[0] - u[0] * v_par, kin.vel[1] - u[1] * v_par];
    let speed_sq = dot(kin.vel, kin.vel);

    let hit_radius = ship_radius * 0.6 + 0.005;
    let on_course = if speed_sq > 1e-10
        && v_par > 0.0
        && map.segment_clear(kin.center, goal, ship_radius)
    {
        let t_cpa = dot(to_goal, kin.vel) / speed_sq;
        let miss = norm([
            to_goal[0] - kin.vel[0] * t_cpa,
            to_goal[1] - kin.vel[1] * t_cpa,
        ]);
        (t_cpa > 0.0 && miss < hit_radius).then_some((t_cpa, miss))
    } else {
        None
    };

    if let Some((t_cpa, miss)) = on_course
        && dist < ship_radius * 4.5
        && t_cpa < kin.t_flip * 1.5
    {
        let angle = cross(u, kin.fwd).atan2(dot(u, kin.fwd));
        let max_angle = angle
            .abs()
            .max((angle + kin.omega * t_cpa).abs())
            .min(PI * 0.5);
        let perp_push = 0.5 * kin.a_max * max_angle.sin() * t_cpa * t_cpa;
        return if dot(kin.fwd, u) > 0.92 && miss + perp_push < hit_radius {
            Guidance::Direct([true, true])
        } else {
            Guidance::Direct([false, false])
        };
    }

    let accel = if v_par >= 0.0 {
        let disc = (v_par * v_par + 2.0 * kin.a_max * dist).max(0.0);
        let t_go = ((-v_par + disc.sqrt()) / kin.a_max).max(1.0);
        let a_perp = [-v_perp[0] * 2.5 / t_go, -v_perp[1] * 2.5 / t_go];
        let a_perp_mag = norm(a_perp);
        if a_perp_mag < kin.a_max {
            let a_par = (kin.a_max * kin.a_max - a_perp_mag * a_perp_mag)
                .max(0.0)
                .sqrt();
            [u[0] * a_par + a_perp[0], u[1] * a_par + a_perp[1]]
        } else {
            let v_des_mag = (2.0 * kin.a_max * dist).sqrt();
            [
                u[0] * v_des_mag - kin.vel[0],
                u[1] * v_des_mag - kin.vel[1],
            ]
        }
    } else {
        let v_des_mag = (2.0 * kin.a_max * dist).sqrt();
        [
            u[0] * v_des_mag - kin.vel[0],
            u[1] * v_des_mag - kin.vel[1],
        ]
    };

    Guidance::Steer {
        accel: normalize(accel).unwrap_or(u),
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
    let v_par = dot(kin.vel, u);
    let speed = norm(kin.vel);

    let u_next = normalize(torus_vec(goal, next_goal)).unwrap_or(u);
    let turn_cos = dot(u, u_next);
    let turn_severity = (1.0 - turn_cos).max(0.0);
    let cruise_cap = (kin.a_max * kin.t_flip * 3.5).max(0.004);
    let v_corner = if turn_severity < 0.08 {
        cruise_cap
    } else {
        let turn_radius = (ship_radius * 2.5).max(0.06);
        (kin.a_max * turn_radius / turn_severity)
            .sqrt()
            .min(cruise_cap)
    };

    let brake_buffer = v_par.max(0.0) * kin.t_flip;
    let eff_dist = (dist - brake_buffer).max(0.0);
    let v_des_mag = (v_corner * v_corner + 2.0 * kin.a_max * eff_dist * 0.85)
        .sqrt()
        .min(cruise_cap);
    let dv = [
        u[0] * v_des_mag - kin.vel[0],
        u[1] * v_des_mag - kin.vel[1],
    ];
    let thrust = norm(dv) > kin.a_max * 0.5 || speed < v_des_mag;
    Some((normalize(dv).unwrap_or(u), thrust))
}