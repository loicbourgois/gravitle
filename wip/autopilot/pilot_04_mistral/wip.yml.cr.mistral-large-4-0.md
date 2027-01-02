````md
# Reasoning

Reviewed pilot_04_mistral against the specifications:

- `specifications/autopilot/pilot_04_mistral.md` requires advanced navigation to complete tasks as fast as possible, with `memory.md` as a freeform design document. Both are satisfied: `memory.md` documents the design, and `mod.rs` implements exact open-tour TSP (Held–Karp ≤13 stars), simulated-annealing fallback with deterministic 2-opt polish, predictive speed-aware avoidance, braking-limited speed profiles, distance-aware heading tolerance, and duty-cycled fine corrections.
- `specifications/autopilot/README.md` constraints checked:
  - Secret sauce isolated to `pilot_04_mistral/mod.rs`; shared pure math (`torus_delta`, `torus_distance`) comes from `maths` — no cross-pilot sharing of route/obstacle logic.
  - `shortest_path_around_obstacle` is pilot-local (`avoidance_vector`), not shared.
  - Fair information access: `command` receives `world`, `blueprint`, `target`, `asteroids`, `ship_radius` — same surface as the other custom pilots (05/06).
  - No preplanning before startup; all compute happens inside per-step `command` calls within the evaluator-enforced ms budget (logs show 0 aborted steps for pilot_04).
  - `memory.md` is present and documents the reasoning.
- No `TODO`/`FIXME` markers exist in the provided pilot_04 sources, and `lint.log` shows a clean build. The `_asteroids` parameter is intentionally unused because avoidance reads asteroid particles directly from the world (identical information), which is consistent with the other custom pilots.

# Executive summary
- pilot_04 implementation matches all applicable specifications.
- No TODOs remain in the pilot_04 code.
- No code changes are required.

# Updates

No changes. `file://./../../../../gravitle/autopilot/src/pilot_04_mistral/mod.rs` and `file://./../../../../gravitle/autopilot/src/pilot_04_mistral/memory.md` already conform to `file://./../../../../gravitle/specifications/autopilot/pilot_04_mistral.md` and the shared autopilot constraints.

# Status

OK
````