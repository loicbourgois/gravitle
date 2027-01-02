# Reasoning

Pilot 03 replays committed avoidance actions without checking their predicted trajectory against the latest state. Re-evaluate commitments before reuse and discard those ranked worse than nominal guidance.

Also count the initial action within `AVOID_COMMIT_STEPS`, rather than committing for one additional step. No TODOs appear in the supplied implementation.

# Executive summary

- Revalidate committed avoidance actions using current kinematics.
- Correct the avoidance commitment duration.
- No tests added; lint and evaluation not rerun.

# Updates

## file://./../../../../gravitle/autopilot/src/pilot_03_advanced/mod.rs

### Replace `Controller::command`

```rust
pub(super) fn command(
    &mut self,
    world: &World,
    blueprint: &ShipBlueprint,
    target: [f64; 2],
    asteroids: &[Asteroid],
    ship_radius: f64,
) -> [bool; 2] {
    let snapshot = particles(world);
    let target_exists = snapshot.iter().any(|particle| {
        particle.kind == Kind::Unlighted
            && torus_distance(
                [f64::from(particle.p.x), f64::from(particle.p.y)],
                target,
            ) < TARGET_TOLERANCE
    });

    if !target_exists {
        self.reset();
        return [false; 2];
    }

    let target_changed = self
        .last_target
        .is_none_or(|prev| torus_distance(prev, target) >= TARGET_TOLERANCE);
    let contact = snapshot.iter().any(|particle| {
        particle.kind == Kind::Asteroid
            && particle.collision_response_count > 0
    });

    if target_changed || contact {
        self.committed_steps = 0;
        self.last_target = Some(target);
        self.cached_waypoint = None;
        self.waypoint_age = 0;
    }

    let kin = extract_kinematics(world, blueprint);
    let (waypoint, heading_to_target) =
        self.update_waypoint(kin.pose.pos, target, asteroids, ship_radius);
    let (best_disp, nominal_heading, est_time) = best_intercept(
        &kin,
        waypoint,
        heading_to_target,
        asteroids,
        ship_radius,
    );
    let init_dist_sq: Vec<f64> = asteroids
        .iter()
        .map(|asteroid| torus_distance_sq(kin.pose.pos, asteroid.position))
        .collect();

    let nominal_action = if heading_to_target
        && hits_target_with_both_boosters(
            &kin,
            best_disp,
            asteroids,
            ship_radius,
            &init_dist_sq,
            (est_time.ceil() as u32).min(MAX_DIRECT_BURN_STEPS),
        ) {
        [true, true]
    } else {
        attitude_action(
            wrap_angle(nominal_heading - kin.pose.heading),
            kin.pose.omega,
            &kin,
        )
    };

    if asteroids.is_empty() {
        self.committed_steps = 0;
        return nominal_action;
    }

    let ctx = RolloutContext {
        kin: &kin,
        nominal_action,
        target,
        waypoint,
        initial_disp: best_disp,
        heading_to_target,
        asteroids,
        ship_radius,
        init_dist_sq: &init_dist_sq,
    };
    let nominal_outcome = simulate_rollout(&ctx, None);

    if nominal_outcome.contacts == 0 {
        self.committed_steps = 0;
        return nominal_action;
    }

    if self.committed_steps > 0 {
        let committed_outcome = simulate_rollout(
            &ctx,
            Some((
                Override::Action(self.committed_action),
                self.committed_steps,
            )),
        );

        if !is_better(&nominal_outcome, &committed_outcome) {
            self.committed_steps -= 1;
            return self.committed_action;
        }

        self.committed_steps = 0;
    }

    let best_action = choose_avoidance_action(
        &ctx,
        nominal_heading,
        nominal_action,
        nominal_outcome,
    );
    self.committed_action = best_action;
    self.committed_steps = AVOID_COMMIT_STEPS.saturating_sub(1);
    best_action
}
```

# Status

REVIEW