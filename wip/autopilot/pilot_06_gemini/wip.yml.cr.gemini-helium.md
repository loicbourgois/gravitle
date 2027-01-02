# Reasoning

Comparing `report.yml` against the prior benchmark noted in `memory.md` shows regressions across every test case for `pilot_06`:
- `01`: `283` -> `298` steps
- `02`: `648` -> `1241` steps (`path_length` `2.730` vs `1.641` for `01_naive`; `1933` fuel)
- `03`: `601` -> `1204` steps (`path_length` `2.007` vs `0.626` for `01_naive`; `1620` fuel)
- `04`: `1176` -> `1554` steps (`1249` fuel, `0.80` fuel/step on a `1.042` path)
- `05`: `1623` (`410` contacts) -> `1859` steps (`751` contacts)
- `06`: `1364` (`56` contacts) -> `4000` step limit (`2/3` stars, `501` contacts, `path_length` `5.516`)

Four root causes in `pilot_06_gemini/mod.rs`:
1. **Over-wide thrust/alignment windows in `attitude_command`**: `align_deadband = 0.16`, `omega_deadband = alpha_step * 4.0`, `thrust_window = 0.36` (20.6°), and `secondary_window = 0.24` (13.8°) apply double-booster thrust with zero torque while badly misaligned, both during asteroid avoidance (where `is_final = false` forced the wide cruise band) and during long-range final approach (`dist >= ship_radius * 5.0`).
2. **Discontinuities and over-acceleration in `final_guidance`**:
   - Hard jump from `accel = u` to `m_hat * a_lat + u * a_par` at `miss = 0.75 * hit_radius`.
   - Hard 49.5° jump where `a_par` drops to `0.0` at `a_lat > 0.65 * a_max`.
   - Uncorrectable miss fallback blends `-v_hat + 0.5 * m_hat` (reducing retrograde braking by ~11% when already overshooting).
   - No speed cap before intermediate stars: blasting straight through an earlier star at peak speed causes massive overshoots (`02`: `2.730`, `03`: `2.007`) and slow 180° flip delays (`t_flip ≈ 200` steps) on clustered stars (`04`, `06`).
3. **Hit-radius mismatch**: `contact_escape` and `nearest_threat` use `ship_radius * 0.65 + 0.005`, while a shared helper keeps all three consistent at `ship_radius * 0.6 + 0.005`.
4. **No multi-star approach awareness**: `final_guidance` can read remaining `Kind::Unlighted` stars from `world` (same information available to `pilot_03`, `pilot_04`, `pilot_05`) with zero allocations to compute a corner-matched `v_cap` when another star requires a turn (`turn_severity >= 0.2`), while keeping full-speed dash for the final star.

# Executive summary
- Added `FINAL_HIT_RADIUS_FACTOR` / `FINAL_HIT_RADIUS_PAD` and `final_hit_radius()` so `final_guidance`, `contact_escape`, and `nearest_threat` share the exact same radius (`ship_radius * 0.6 + 0.005`).
- Tightened `attitude_command` windows (`0.08 / 0.14 / 0.08` tight, `0.12 / 0.22 / 0.14` cruise, `omega_deadband` `2.0 / 2.5 * alpha_step`) and passed `tight = true` during asteroid avoidance.
- Added zero-allocation `next_star_after()` and `approach_speed_cap()` so `final_guidance` matches corner speed on intermediate stars (`turn_severity >= 0.2`) and still dashes full speed through the last star.
- Removed all `final_guidance` heading discontinuities (`miss` threshold jump and `a_lat = 0.65 * a_max` step jump), added a coast deadband near `v_cap`, and switched the uncorrectable-miss fallback to pure retrograde braking `-v_hat`.
- Updated `pilot_06_gemini/memory.md`.

# Updates

## file://./../../../../gravitle/autopilot/src/pilot_06_gemini/mod.rs

### Constants and `final_hit_radius` helper
```rust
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
```

### `Controller::command`
```rust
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
```

### `attitude_command`
```rust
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
```

### `ObstacleMap::contact_escape` and `ObstacleMap::nearest_threat`
```rust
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
```

### `next_star_after`, `approach_speed_cap`, and `final_guidance`
```rust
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
```

## file://./../../../../gravitle/autopilot/src/pilot_06_gemini/memory.md

### Record regression diagnosis and applied fixes
```md
  - Regression diagnosis (`report.yml`): 01 `298`, 02 `1241` (`path 2.730`, `1933` fuel), 03 `1204` (`path 2.007`, `1620` fuel), 04 `1554` (`1249` fuel, `0.80`/step, `path 1.042`), 05 `1859` (`751` contacts), 06 `4000` fail (`2/3`, `501` contacts, `path 5.516`).
  - Causes: widened `attitude_command` (`thrust_window = 0.36`, `secondary_window = 0.24`, `omega_deadband = 4 * alpha_step`) fired misaligned double thrust during avoidance and long-range final approach; `final_guidance` had discontinuous jumps at `miss = 0.75 * hit_radius` and `a_lat = 0.65 * a_max`, weakened braking with `-v_hat + 0.5 * m_hat`, and accelerated through intermediate stars with no next-star corner cap.
  - Applied: tightened `attitude_command` (`0.08 / 0.14 / 0.08` tight, `0.12 / 0.22 / 0.14` cruise, `omega_deadband = 2.0 / 2.5 * alpha_step`) with `tight = true` for avoidance; unified `final_hit_radius(ship_radius) = ship_radius * 0.6 + 0.005`; added zero-allocation `next_star_after` and `approach_speed_cap` (`turn_severity >= 0.2`); made `final_guidance` continuous with coast band near `v_cap` and pure `-v_hat` braking on uncorrectable misses.
```

# Status

REVIEW