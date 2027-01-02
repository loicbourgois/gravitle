# Reasoning

Compared the autopilot specifications against the supplied Starlight engine (`world.rs`, `particle.rs`, `math.rs`) and ship blueprint references (`ship.txt`, `ship.js`, `generate/blueprint/__init__.py`). The physics, ship layout/orientation, test-case defaults, pilot list, and bar-graph ratio examples are consistent. Two concrete differences exist between the end-condition requirements in `specifications/autopilot/README.md` and the victory tracking implemented in `world.rs`.

# Executive summary

- Victory gating in `world.rs` (`move_start.is_some()`) differs from the spec's end condition ("after all stars are lighted").
- `world.rs`'s `victory_duration` excludes pre-activation steps, which conflicts with the spec's goal of encouraging pilots to start boosters ASAP if used as the evaluated step metric.

# Updates

## Victory condition requires booster activation in `world.rs`

```sh
# file://./../../../gravitle/specifications/autopilot/README.md
# End condition
each test stops after N steps or after all stars are lighted

# file://./../../../gravitle/specifications/autopilot/README.md
# End condition
we assume all test case require firing bossters to reach stars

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
The specification states tests stop after N steps or after all stars are lighted, while world.rs only records victory = 1 once at least one booster has activated (move_start.is_some()). Although the spec assumes all test cases require firing boosters, an adapter relying solely on world.victory == 1 will differ from the stated end condition if all stars are ever lighted before move_start is set.

# Clarification
Should the autopilot harness stop immediately when all stars are lighted regardless of move_start, or should it require world.victory == 1 (including move_start.is_some())?
```

## `victory_duration` excludes pre-activation delay vs ASAP booster incentive

```sh
# file://./../../../gravitle/specifications/autopilot/README.md
# End condition
we want to encourage each pilot to start boosters ASAP

# file://./../../../gravitle/specifications/autopilot/README.md
# Constraints
Must use the exact code from starlight
ok to build adapters if needed

# file://./../../../gravitle/front/starlight/engine/src/world.rs
# World::update_04
self.victory_end = Some(self.step);
self.victory_duration = Some(self.step - self.move_start.unwrap());

# Reason
world.rs computes victory_duration starting from move_start (first booster activation) rather than step 0, so waiting before firing boosters does not worsen victory_duration. In contrast, victory_end counts total steps from step 0. The spec does not specify which field backs the reported/graphed step count.

# Clarification
Should stats and bar graphs report total steps from step 0 (victory_end / step) or post-activation steps (victory_duration)?
```

# Status
REVIEW