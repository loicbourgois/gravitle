# Reasoning

Reviewed `pilot_06_gemini` against `specifications/autopilot/README.md`, `specifications/autopilot/pilot_06_gemini.md`, and `world.rs` physics. `pilot_06_gemini` is properly isolated, uses only shared pure math (`torus_delta`, `torus_distance`), matches Verlet velocity/thrust conventions, and passes `lint.log` cleanly.

Two concrete bugs found in `pilot_06_gemini/mod.rs`:
1. **`Ord`/`Eq` inconsistency on `QueueNode`**: `PartialEq::eq` compares `f`, `g`, and `idx` via `to_bits()`, whereas `Ord::cmp` compares only `f` and `idx` via `total_cmp`. This violates Rust's `Eq`/`Ord` contract. Including `self.g.total_cmp(&other.g)` in `cmp` (breaking `f`-ties toward larger `g`, i.e., closer to goal) and delegating `eq` to `self.cmp(other).is_eq()` fixes the contract and slightly speeds up A*.
2. **Asteroid avoidance skip on star overshoot**: `ObstacleMap::avoidance_vector` skips an asteroid whenever `star_dist + ship_radius * 0.5 < obs_dist - radius`, without checking whether the ship is actually moving toward the star before the asteroid. After overshooting a star while drifting toward an asteroid, `star_dist` is still small and avoidance is skipped. Passing `final_goal: Option<[f64; 2]>` and requiring `star_t_cpa > 0.0 && star_t_cpa < t_cpa` fixes this. Also removed the redundant `.min(obs_dist / speed * 1.5)` guard since `t_cpa = dot(rel, vel) / speed_sq <= obs_dist / speed` by Cauchy-Schwarz.

# Executive summary

- Fix `QueueNode` `PartialEq`/`Ord` inconsistency and tie-break A* `f`-ties by larger `g`.
- Guard `avoidance_vector`'s final-star skip with `star_t_cpa > 0.0 && star_t_cpa < t_cpa` and drop the redundant `obs_dist / speed * 1.5` check.
- Update `Controller::command` call site and `memory.md`.

# Updates

## file://./../../../../gravitle/autopilot/src/pilot_06_gemini/mod.rs

### Pass `final_goal` to `avoidance_vector` in `Controller::command`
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
```

### Guard final-star skip with `star_t_cpa` in `ObstacleMap::avoidance_vector`
```rust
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
        let final_info = final_goal.map(|goal| {
            let to_star = torus_vec(kin.center, goal);
            (norm(to_star), dot(to_star, kin.vel) / speed_sq)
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
            if let Some((star_dist, star_t_cpa)) = final_info
                && star_t_cpa > 0.0
                && star_t_cpa < t_cpa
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
```

### Make `QueueNode` `PartialEq` and `Ord` consistent
```rust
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
```

## file://./../../../../gravitle/autopilot/src/pilot_06_gemini/memory.md

### Record the two fixes
```markdown
  - `avoidance_vector` gates its final-star skip on `star_t_cpa > 0.0 && star_t_cpa < t_cpa` in addition to `star_dist + ship_radius * 0.5 < obs_dist - radius`, and removes the redundant `obs_dist / speed * 1.5` check.
  - `QueueNode` aligns `PartialEq` with `Ord` and breaks `f`-ties toward larger `g`.
```

# Status

REVIEW