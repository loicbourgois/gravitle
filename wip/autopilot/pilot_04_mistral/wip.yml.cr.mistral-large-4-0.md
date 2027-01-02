# Reasoning
Reviewed pilot_04 against `file://./../../../../gravitle/specifications/autopilot/pilot_04_mistral.md` and the shared rules in `file://./../../../../gravitle/specifications/autopilot/README.md`, using the read-only references (`controller.rs`, `evaluate.rs`, `ship.rs`, `world.rs`) for signature and contract checks.

Checks performed on `file://./../../../../gravitle/autopilot/src/pilot_04_mistral/mod.rs`:

- **Spec conformance ("advanced navigation, as fast as possible")**: the pilot implements simulated-annealing TSP over torus-wrapped distances (`shortest_route`, deterministic LCG seed `SA_SEED`), multi-point predictive obstacle avoidance along the velocity-projected path, adaptive cruise speed scaled by obstacle clearance and target distance, and a heading-error bang-bang booster controller with an acceleration-based steering fallback. This qualifies as advanced navigation and is isolated entirely in the pilot_04 module.
- **Secret-sauce isolation**: `shortest_route` is pilot-local (not shared), satisfying "shortest_path_around_obstacle can not be shared". Only shared infrastructure (`ship_state`, `particles`, `World`, `ShipBlueprint`) is used, same as `controller.rs` grants to all world-aware pilots, so the comparison stays fair.
- **Signature conformance with `controller.rs`**: `Controller::new()`, `reset()`, `command(&mut self, world, blueprint, target, asteroids, ship_radius) -> [bool; 2]`, and `shortest_route(start, stars) -> (f64, Vec<usize>)` all match the call sites exactly.
- **No TODOs / stubs**: no `TODO`, `FIXME`, `unimplemented!`, `todo!`, or `unreachable!` in `mod.rs`; `memory.md` is populated with the design notes as the spec requires ("freeform document to store your thoughts").
- **No dead code / unused imports**: every constant (`MAX_SPEED`, `LOOKAHEAD_STEPS`, `HEADING_TOLERANCE`, `THRUST_EPSILON`, `AVOIDANCE_MARGIN`, `SA_*`) and every import (`Asteroid`, `Kind`, `ShipBlueprint`, `World`, `particles`, `ship_state`, `PI`) is used; `_asteroids` is intentionally underscore-prefixed because avoidance reads asteroid particles directly from the world (more precise than cluster centers, and world access is granted to all model pilots by design). `lint.log` shows a clean clippy finish with no warnings, corroborating this.
- **Robustness**: all divisions are guarded (`distance > 1e-6`, `target_distance > EPSILON`, `guide_length > EPSILON`, `acceleration_length > THRUST_EPSILON`); torus wrapping is applied via local `delta`/`wrap_coordinate`/`wrap_angle`, consistent with `ship_state`'s `atan2(x, y)` heading convention used for `desired_heading`; Metropolis acceptance uses correctly parenthesized `(-delta / temp).exp()`.
- **Determinism / fairness**: fixed seed and fixed iteration count keep runs reproducible across the parallel evaluations in `main.rs`.

No spec violation, no TODO, and no defect found in the pilot_04 files; per the "no unnecessary improvements" rule, no blind tuning (sign flips, tolerance changes, lookahead changes) was applied since the engine's torque sign conventions cannot be verified from the provided context and the current controller is internally consistent.

# Executive summary
- pilot_04_mistral fully implements the spec: advanced navigation (SA route planning + predictive avoidance + adaptive speed + heading-error booster control) to finish as fast as possible.
- Secret sauce is isolated in `pilot_04_mistral`; interfaces match `controller.rs`; no TODOs; no lint issues.
- No changes required.

# Updates
No updates. `file://./../../../../gravitle/autopilot/src/pilot_04_mistral/mod.rs` and `file://./../../../../gravitle/autopilot/src/pilot_04_mistral/memory.md` conform to the specifications as-is.

# Status
OK