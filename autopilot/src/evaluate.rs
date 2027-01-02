use super::maths::torus_distance;
use super::pilot_worker::PilotWorker;
use super::png::Colors;
use super::{
    Autopilot, BoosterSnapshot, ImageTrace, Kind, Particle, Result,
    SHIP_PARTICLE_DIAMETER, ShipBlueprint, ShipSnapshot, Stats, TestCase, World,
    load_ship, make_world, particles, save_png, ship_snapshot, ship_state,
};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(serde::Deserialize)]
struct Config {
    ms_per_step: f64,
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

    let budget = Duration::try_from_secs_f64(config.ms_per_step / 1000.0)
        .map_err(|error| {
            format!(
                "ms_per_step must be finite, positive, and representable: {error}"
            )
        })?;
    if budget.is_zero() {
        return Err("ms_per_step must represent a positive duration".into());
    }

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
    let mut controller = PilotWorker::new(autopilot, budget);
    let trace = simulate(
        &mut world,
        &blueprint,
        &mut controller,
        &case,
        max_steps,
    )?;
    let (planned_distance, route) =
        controller.plan().cloned().unwrap_or_default();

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
        aborted_steps: controller.aborted_steps(),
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
    controller: &mut PilotWorker,
    case: &TestCase,
    max_steps: u32,
) -> Result<SimulationTrace> {
    let ship_radius = blueprint
        .parts
        .iter()
        .map(|&(x, y, _)| x.hypot(y) + SHIP_PARTICLE_DIAMETER * 0.5)
        .fold(0.0_f64, f64::max);
    let stars_end = blueprint.parts.len() + case.stars.len();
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
        if particles(world)[blueprint.parts.len()..stars_end]
            .iter()
            .all(|particle| particle.kind == Kind::Lighted)
        {
            break;
        }

        let state = ship_state(world, blueprint);
        let command = controller.command(world, case, ship_radius)?;

        for (index, activated) in command.into_iter().enumerate() {
            world.set_particle_activated(
                blueprint.boosters[index],
                u32::from(activated),
            );
            trace.fuel_used += u64::from(activated);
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

    Ok(trace)
}