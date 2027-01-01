````md
# Reasoning

I compared the autopilot specification (README) and the pilot_04 spec against the supplied Rust references (autopilot.rs, controller.rs, ship.rs, evaluate.rs, world.rs). Autopilot ids/names, output naming, the four output files per test case, the end condition, the ship blueprint loading, and the booster/starlight tracing all line up across spec and code. The one place where the desired behavior and the existing reference cannot both hold under a single reading is the "same information / fair comparison" requirement versus the asymmetric information actually dispatched to each pilot in controller.rs.

# Executive summary

One confirmed inconsistency: the spec requires equal information access for a fair comparison of autopilots, but `Controller::plan_route` and `Controller::command` hand different inputs to different pilots (Naive/Pid receive only a derived `ShipState`, while Advanced/Mistral/Gpt/Gemini receive the raw `World` and `ShipBlueprint`; only the shared pilots receive the `remaining` set in `plan_route`).

# Updates

## Unequal information dispatched to autopilots vs "same information / fair comparison"

```sh
# file://./../../../../gravitle/specifications/autopilot/README.md
# Autopilots (and Goal)
# Goal: "Implement and compare different autopilot logic"
# Autopilots: "make sure models in charge of custom engines have access to the same information
#             we want a fair comparison"

# file://./../../../../gravitle/autopilot/src/controller.rs
# Controller::plan_route
# let remaining: Vec<usize> = (0..stars.len()).collect();
# match self {
#     Self::Naive(_) => pilot_01_naive::shortest_route(start, stars, &remaining),
#     Self::Pid(_)   => pilot_02_pid::shortest_route(start, stars, &remaining),
#     Self::Advanced(_) => pilot_03_advanced::shortest_route(start, stars, &remaining),
#     Self::Mistral(_) => pilot_04_mistral::shortest_route(start, stars),
#     Self::Gpt(_)     => pilot_05_gpt::shortest_route(start, stars),
#     Self::Gemini(_)  => pilot_06_gemini::shortest_route(start, stars),
# }

# Controller::command
# let state = ship_state(world, blueprint);
# match self {
#     Self::Naive(controller) => controller.command(&state, target, asteroids, ship_radius),
#     Self::Pid(controller)   => controller.command(&state, target, asteroids, ship_radius),
#     Self::Advanced(controller) => controller.command(world, blueprint, target, asteroids, ship_radius),
#     Self::Mistral(controller)  => controller.command(world, blueprint, target, asteroids, ship_radius),
#     Self::Gpt(controller)      => controller.command(world, blueprint, target, asteroids, ship_radius),
#     Self::Gemini(controller)   => controller.command(world, blueprint, target, asteroids, ship_radius),
# }
# (ShipState exposes only center + heading; World + ShipBlueprint expose all raw particle/link data)

# Reason
# The README states the goal is to "compare different autopilot logic" and requires that pilots
# have "access to the same information ... fair comparison". The reference dispatch does not give
# all pilots the same information: Naive and Pid receive only the derived ShipState
# (center, heading) and the remaining-star list, while Advanced, Mistral, Gpt and Gemini receive
# the full World and ShipBlueprint (from which ShipState is derivable, plus everything else), and
# only the shared pilots receive the `remaining` argument in plan_route. Under the reading that
# "same information" means identical information for every autopilot being compared, the code
# cannot satisfy the spec; under the reading that it only means custom engines must not be
# disadvantaged (a superset is acceptable), the code complies. The two readings are mutually
# exclusive, so the requirement and the reference cannot hold together without clarification.

# Clarification
# Does "access to the same information ... fair comparison" require every autopilot's
# plan_route/command to receive identical inputs, or is it sufficient that custom engines
# (04-06) receive at least the information shared pilots (01-02) receive?
```

# Status
REVIEW
````