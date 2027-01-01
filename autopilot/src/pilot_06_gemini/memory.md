# pilot_06_gemini notes

- World physics: zero drag, Verlet `p - pp` stores exact step displacement even across torus wrap-around; booster thrust is `-particle.direction * 0.0001`; asteroids are static.
- Route planning (`Controller::plan_route`) receives only `start` and `stars` (no asteroids). Uses Held-Karp (`n <= 12`) and nearest-neighbor + 2-opt (`n > 12`) on torus distance.
- Navigation: 64x64 torus A* with clearance penalty, line-of-sight string pulling, velocity-matched cornering, ZEM/PN final intercept with overshoot braking when `a_perp_mag >= a_max`, and urgency-weighted asteroid avoidance.
- Fixes applied:
  - `segment_point_clearance` anchors on the segment midpoint so points near `0.5` away from an endpoint don't wrap to the wrong side.
  - `on_course` final dash checks full `ship_radius` clearance and gates on `t_cpa < kin.t_flip * 1.5` to avoid drifting slowly into the star.
  - `attitude_command` fast-thrust guard requires `e * kin.omega > 0.0 && kin.omega.abs() <= omega_des_mag` (closing within braking curve) or `kin.omega.abs() < omega_deadband`; `e * kin.omega < 0.0` means spinning away from `a_des`.
  - `final_guidance` uses PN gain `N = 2.5` (`-2.5 * v_perp / t_go`) instead of `1 / 0.65` (`~1.54 < 2`) to prevent diverging lateral acceleration near intercept.
  - `avoidance_vector` compares `star_dist + ship_radius * 0.5 < obs_dist - radius`, subtracts `kin.t_flip * 0.5` from `t_cpa` when computing `lateral_cap`, and scales retrograde weight (`0.2` vs `0.85`) by lateral clearance feasibility.
  - `update_waypoints` tracks `plan_origin` so drift on `waypoint_idx == 0` is detected immediately.
  - `astar` stores `g` in `QueueNode` and skips stale heap entries.
  - `avoidance_vector` gates its final-star skip on `star_t_cpa > 0.0 && star_t_cpa < t_cpa` in addition to `star_dist + ship_radius * 0.5 < obs_dist - radius`, and removes the redundant `obs_dist / speed * 1.5` check.
  - `QueueNode` aligns `PartialEq` with `Ord` and breaks `f`-ties toward larger `g`.