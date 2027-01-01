# Reasoning

Four specification/reference conflicts need clarification: ship construction and placement, termination semantics, and whether shortest-route requirements are mandatory guarantees.

# Executive summary

- Generated ship data conflicts with runtime `ship.txt` loading.
- The generated ship center conflicts with the YAML-driven start position.
- Engine victory requires movement, unlike the specified end condition.
- Pilots 04 and 05 do not guarantee the shortest route required by test case 04.

# Updates

## Runtime ship loading versus generated static data

```sh
# file://./../../../gravitle/specifications/autopilot/README.md
# Ship
read gravitle/blueprint/ship.txt directly, and build the particles&links at runtime

# file://./../../../gravitle/generate/blueprint/__init__.py
# blueprint()
s = read(path.format(HOME=HOME, name=name, extension="txt"))

# blueprint(), output
write_force(path.format(HOME=HOME, name=name, extension="js"), str_)

# file://./../../../gravitle/front/starlight/ship.js
# Generated ship data
// Generated from generate/blueprint.py
const ship = {

# Reason
The supplied construction path reads the text blueprint during generation and emits static JavaScript containing the parts and links. Consuming that generated data does not perform the specified direct text read and particle/link construction at runtime. Both can coexist only if the generated artifact is excluded from autopilot construction and a separate runtime loader exists; no such loader is supplied.

# Clarification
Is ship.js exclusively front-end context, or is it also intended as autopilot input?
Which supplied component is responsible for reading ship.txt and constructing particles and links at runtime?
```

## Generated ship center versus configured start position

```sh
# file://./../../../gravitle/specifications/autopilot/README.md
# Test cases
unless explitely stated otherwise in the specs, ship should start at (0.5 ; 0.25)
this should be configured in the yaml level definition
not as a default in code

# file://./../../../gravitle/generate/blueprint/__init__.py
# blueprint(), centering
c["x"] += 0.5 - center["x"]
c["y"] += 0.5 - center["y"]

# file://./../../../gravitle/front/starlight/ship.js
# center
center: {
    x: 0.5,
    y: 0.5000000000000001,
},

# Reason
The generated artifact hard-codes a center of approximately (0.5, 0.5), whereas the specified initial center is (0.5, 0.25), supplied through YAML rather than a code default. Using the generated coordinates directly as the initial world placement cannot satisfy both requirements. A blueprint-local coordinate system with a subsequent YAML-driven translation could reconcile them, but that transformation is not shown.

# Clarification
Are the generated coordinates strictly blueprint-local rather than initial world coordinates?
Where is the YAML-driven placement that transforms the blueprint to the required starting position?
```

## Movement-gated victory versus all-stars end condition

```sh
# file://./../../../gravitle/specifications/autopilot/README.md
# End condition
each test stops after N steps or after all stars are lighted

# file://./../../../gravitle/front/starlight/engine/src/world.rs
# World::update_04
/// Apply accumulated responses, advance movable particles, and record victory
/// when all stars are lighted after movement has begun.

if c_unlighted == 0 && self.victory != 1 && self.move_start.is_some() {
    self.victory_end = Some(self.step);
    self.victory_duration = Some(self.step - self.move_start.unwrap());
    self.victory_fuel_used = Some(self.fuel_used);
    self.victory = 1;
}

# Reason
The engine does not record victory when all stars are lighted unless a booster has previously activated and set move_start. For example, an initially overlapping star can be lighted during update_02 while all boosters remain off, yet victory remains unset. The specification contains no movement prerequisite, so World.victory cannot directly represent the stated end condition in that case.

# Clarification
Should evaluation terminate by independently checking star kinds instead of relying on World.victory?
Is movement intended to be an additional termination prerequisite?
```

## Shortest-path requirement versus heuristic route planners

```sh
# file://./../../../gravitle/specifications/autopilot/test_case_04.md
# Setup
something with 4 stars, unsorted

we want the ship to take the shortest path

# file://./../../../gravitle/autopilot/src/pilot_04_mistral/mod.rs
# shortest_route
let candidate = distance(position, stars[star_index]);
if candidate < best_distance {

# improve_route invocation
improve_route(start, stars, &mut route);

# file://./../../../gravitle/autopilot/src/pilot_05_gpt/mod.rs
# shortest_route
// Try every first star, then improve each open route with 2-opt.

let next = (0..remaining.len())
    .min_by(|&left, &right| {

# Reason
Pilot 04 constructs a nearest-neighbor route and applies local 2-opt improvement. Pilot 05 repeats nearest-neighbor construction with different first stars and applies 2-opt, but still performs no exhaustive or dynamic-programming optimization. Neither algorithm guarantees a globally shortest route, so neither establishes compliance with an unconditional shortest-path requirement.

# Clarification
Does test case 04 require a globally shortest open route on the torus for every autopilot, or is heuristic route improvement sufficient?
If global optimality is required, what acceptance criterion distinguishes a shortest route from a merely improved route?
```

# Status
REVIEW