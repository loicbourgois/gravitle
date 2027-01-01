use super::maths::torus_distance;
use super::{
    Autopilot, BoosterSnapshot, Controller, ImageTrace, Kind, Particle, Result,
    SHIP_PARTICLE_DIAMETER, ShipBlueprint, ShipSnapshot, Stats, TestCase, World,
    load_ship, make_world, particles, save_png, ship_snapshot, ship_state,
};
use std::fs;
use std::path::Path;
use std::time::Instant;
use super::png::Colors;

#[derive(serde::Deserialize)]
struct Config {
    transparency: f64,
    ship_period: usize,
    colors: Colors,
}

struct SimulationTrace {
    path: Vec<[f64; 2]>,
    boosters: Vec<BoosterSnapshot>,
    ships: Vec<ShipSnapshot>,
    star_ships: Vec<ShipSnapshot>,
    path_length: f64,
    asteroid_contact_steps: u32,
    fuel_used: u64,
}

pub(super) fn evaluate(
    autopilot: Autopilot,
    case: TestCase,
    max_steps: u32,
    output: &Path,
) -> Result<Stats> {
    let started = Instant::now();
    let config_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/config.yml");
    let config: Config =
        serde_yaml::from_str(&fs::read_to_string(config_path)?)?;

    if !config.transparency.is_finite()
        || !(0.0..=1.0).contains(&config.transparency)
    {
        return Err("transparency must be finite and between 0 and 1".into());
    }

    if config.ship_period == 0 {
        return Err("ship_period must be positive".into());
    }

    let blueprint = load_ship()?;
    let mut world = make_world(&case, &blueprint);
    let mut controller = Controller::new(autopilot);
    let initial_center = ship_state(&world, &blueprint).center;
    let (planned_distance, route) =
        controller.plan_route(initial_center, &case.stars);
    let trace = simulate(
        &mut world,
        &blueprint,
        &mut controller,
        &case,
        &route,
        max_steps,
    );

    let stars_end = blueprint.parts.len() + case.stars.len();
    let stars_lighted = particles(&world)[blueprint.parts.len()..stars_end]
        .iter()
        .filter(|particle| particle.kind == Kind::Lighted)
        .count();
    let success = stars_lighted == case.stars.len();
    let stats = Stats {
        autopilot_id: autopilot.id(),
        autopilot: autopilot.name(),
        test_id: case.id.clone(),
        test_case: case.name.clone(),
        max_steps,
        steps: world.step,
        success,
        end_condition: if success {
            "all_stars_lighted"
        } else {
            "step_limit"
        },
        stars_total: case.stars.len(),
        stars_lighted,
        targets: route.iter().map(|&index| case.stars[index]).collect(),
        planned_distance,
        path_length: trace.path_length,
        asteroid_contact_steps: trace.asteroid_contact_steps,
        fuel_used: trace.fuel_used,
        victory_duration: world.victory_duration,
        final_center: ship_state(&world, &blueprint).center,
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
    };

    let directory = output.join(&case.id);
    fs::create_dir_all(&directory)?;
    fs::write(
        directory.join(format!("{}_stats.yaml", autopilot.id())),
        serde_yaml::to_string(&stats)?,
    )?;

    for (suffix, image_trace) in [
        ("ship_simple", ImageTrace::Path),
        ("booster", ImageTrace::Boosters(&trace.boosters)),
        (
            "ship_full",
            ImageTrace::FullShip {
                snapshots: &trace.ships,
                transparency: config.transparency,
                ship_period: config.ship_period,
            },
        ),
    ] {
        save_png(
            &directory.join(format!("{}_{suffix}.png", autopilot.id())),
            &trace.path,
            &case,
            &trace.star_ships,
            &particles(&world)[..blueprint.parts.len()],
            image_trace,
            &config.colors,
        )?;
    }

    Ok(stats)
}

fn booster_snapshot(
    snapshot: &[Particle],
    blueprint: &ShipBlueprint,
) -> BoosterSnapshot {
    blueprint.boosters.map(|index| {
        let particle = &snapshot[index as usize];
        (
            [
                f64::from(particle.p.x),
                f64::from(particle.p.y),
            ],
            particle.activated == 1,
        )
    })
}

fn simulate(
    world: &mut World,
    blueprint: &ShipBlueprint,
    controller: &mut Controller,
    case: &TestCase,
    route: &[usize],
    max_steps: u32,
) -> SimulationTrace {
    let ship_radius = blueprint
        .parts
        .iter()
        .map(|&(x, y, _)| x.hypot(y) + SHIP_PARTICLE_DIAMETER * 0.5)
        .fold(0.0_f64, f64::max);
    let stars_end = blueprint.parts.len() + case.stars.len();
    let mut previous_target = None;
    let mut recorded_stars = vec![false; case.stars.len()];
    let initial = particles(world);
    let mut trace = SimulationTrace {
        path: vec![ship_state(world, blueprint).center],
        boosters: vec![booster_snapshot(initial, blueprint)],
        ships: vec![ship_snapshot(&initial[..blueprint.parts.len()])],
        star_ships: Vec::new(),
        path_length: 0.0,
        asteroid_contact_steps: 0,
        fuel_used: 0,
    };

    for _ in 0..max_steps {
        let target = {
            let snapshot = particles(world);
            route.iter().copied().find(|&index| {
                snapshot[blueprint.parts.len() + index].kind
                    == Kind::Unlighted
            })
        };
        let Some(target) = target else {
            break;
        };

        if previous_target != Some(target) {
            controller.reset();
            previous_target = Some(target);
        }

        let state = ship_state(world, blueprint);
        let command = controller.command(
            world,
            blueprint,
            case.stars[target],
            &case.asteroids,
            ship_radius,
        );

        for index in 0..2 {
            world.set_particle_activated(
                blueprint.boosters[index],
                u32::from(command[index]),
            );
            trace.fuel_used += u64::from(command[index]);
        }

        world.run_step();

        let snapshot = particles(world);
        let ship = ship_snapshot(&snapshot[..blueprint.parts.len()]);
        trace.boosters.push(booster_snapshot(snapshot, blueprint));

        for (index, star) in snapshot[blueprint.parts.len()..stars_end]
            .iter()
            .enumerate()
        {
            if star.kind == Kind::Lighted && !recorded_stars[index] {
                recorded_stars[index] = true;
                trace.star_ships.push(ship.clone());
            }
        }
        trace.ships.push(ship);

        let center = ship_state(world, blueprint).center;
        trace.path_length += torus_distance(state.center, center);
        trace.path.push(center);

        if snapshot[stars_end..]
            .iter()
            .any(|particle| particle.collision_response_count > 0)
        {
            trace.asteroid_contact_steps += 1;
        }
    }

    trace
}