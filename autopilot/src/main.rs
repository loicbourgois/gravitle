use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use wasm_bindgen::prelude::wasm_bindgen;

mod autopilot;
mod controller;
mod world_adapter;
mod evaluate;
mod maths;
mod pilot_01_naive;
mod pilot_02_pid;
mod pilot_03_advanced;
mod pilot_04_mistral;
mod pilot_05_gpt;
mod pilot_06_gemini;
mod png;
mod report;
mod ship;
mod stats;
mod testcase;

use autopilot::Autopilot;
use controller::Controller;
use world_adapter::{make_world, particles};
use evaluate::evaluate;
use png::{ImageTrace, save_png};
use report::write_report;
use ship::{
    BoosterSnapshot, SHIP_PARTICLE_DIAMETER, ShipBlueprint, ShipSnapshot,
    ShipState, load_ship, ship_snapshot, ship_state,
};
use stats::Stats;
use testcase::{Asteroid, TestCase};

// Compile the original Starlight implementations unchanged.
#[path = "../../front/starlight/engine/src/kind.rs"]
mod kind;
#[path = "../../front/starlight/engine/src/link.rs"]
mod link;
#[path = "../../front/starlight/engine/src/math.rs"]
mod math;
#[path = "../../front/starlight/engine/src/particle.rs"]
mod particle;
#[path = "../../front/starlight/engine/src/point.rs"]
mod point;
#[path = "../../front/starlight/engine/src/sfc32.rs"]
mod sfc32;

mod pilot_worker;
mod world {
    include!("../../front/starlight/engine/src/world.rs");

    pub(super) fn restore_particles(
        world: &mut World,
        particles: Vec<crate::particle::Particle>,
    ) {
        world.particles = particles;
    }
}

use kind::Kind;
use particle::Particle;
use world::{UserKind, World};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(serde::Deserialize)]
struct RunSelection {
    max_steps: u32,
    pilots: std::collections::BTreeMap<String, bool>,
    test_cases: std::collections::BTreeMap<String, bool>,
}

fn load_selection() -> Result<(Vec<Autopilot>, Vec<TestCase>, u32)> {
    let config_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/config.yml");
    let selection: RunSelection =
        serde_yaml::from_str(&fs::read_to_string(config_path)?)?;

    if selection.max_steps == 0 {
        return Err("max_steps must be positive".into());
    }

    let available_pilots = [
        Autopilot::Naive,
        Autopilot::Pid,
        Autopilot::Advanced,
        Autopilot::Mistral,
        Autopilot::Gpt,
        Autopilot::Gemini,
    ];
    let available_cases = ["01", "02", "03", "04", "05"];

    for name in selection.pilots.keys() {
        if !available_pilots.iter().any(|pilot| {
            name == &format!("pilot_{}_{}", pilot.id(), pilot.name())
        }) {
            return Err(format!("unknown pilot selection: {name}").into());
        }
    }

    for id in selection.test_cases.keys() {
        if !available_cases.contains(&id.as_str()) {
            return Err(format!("unknown test case selection: {id}").into());
        }
    }

    let pilots: Vec<Autopilot> = available_pilots
        .into_iter()
        .filter(|pilot| {
            selection
                .pilots
                .get(&format!("pilot_{}_{}", pilot.id(), pilot.name()))
                .copied()
                .unwrap_or(false)
        })
        .collect();

    let cases = available_cases
        .into_iter()
        .filter(|id| {
            selection.test_cases.get(*id).copied().unwrap_or(false)
        })
        .map(|id| -> Result<TestCase> {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("test_case")
                .join(format!("{id}.yml"));
            Ok(serde_yaml::from_str(&fs::read_to_string(path)?)?)
        })
        .collect::<Result<Vec<_>>>()?;

    if pilots.is_empty() || cases.is_empty() {
        return Err("enable at least one pilot and one test case".into());
    }

    Ok((pilots, cases, selection.max_steps))
}

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let first = arguments.next();

    if first.as_deref() == Some("--pilot-worker") {
        let pilot = arguments.next().ok_or("missing worker pilot ID")?;
        if arguments.next().is_some() {
            return Err("unexpected worker arguments".into());
        }
        return pilot_worker::run(&pilot);
    }

    let output =
        PathBuf::from(first.unwrap_or_else(|| "output".to_owned()));

    if arguments.next().is_some() {
        return Err("usage: evaluate.sh [output_directory]".into());
    }

    let (pilots, cases, max_steps) = load_selection()?;
    fs::create_dir_all(&output)?;

    let total = pilots.len() * cases.len();
    let (progress_tx, progress_rx) = std::sync::mpsc::channel();
    let mut workers = Vec::new();

    println!("Evaluations: 0/{total} complete");

    for autopilot in pilots {
        for case in cases.iter().cloned() {
            let directory = output.clone();
            let progress = progress_tx.clone();

            workers.push(thread::spawn(move || {
                let test_id = case.id.clone();
                let result = evaluate(autopilot, case, max_steps, &directory);
                let status = match &result {
                    Ok(stats) if stats.success => "success",
                    Ok(_) => "step limit",
                    Err(_) => "error",
                };

                drop(progress.send((test_id, autopilot.id(), status)));
                result
            }));
        }
    }

    drop(progress_tx);

    for (index, (test_id, pilot_id, status)) in
        progress_rx.into_iter().enumerate()
    {
        println!(
            "Evaluations: {}/{total} complete; case {test_id}, \
             pilot {pilot_id}: {status}",
            index + 1,
        );
    }

    let outcomes: Vec<Result<Stats>> = workers
        .into_iter()
        .map(|worker| match worker.join() {
            Ok(result) => result,
            Err(_) => Err("evaluation worker panicked".into()),
        })
        .collect();
    let results: Vec<Stats> = outcomes.into_iter().collect::<Result<_>>()?;

    write_report(&output, &results)?;

    let home = fs::canonicalize(
        std::env::var_os("HOME").ok_or("HOME is not set")?,
    )?;
    let directory = fs::canonicalize(&output)?;
    let mut ancestor = home.as_path();
    let mut display = PathBuf::from("~");

    while !directory.starts_with(ancestor) {
        display.push("..");
        ancestor = ancestor
            .parent()
            .ok_or("HOME and output must share a filesystem root")?;
    }

    let display = display.join(directory.strip_prefix(ancestor)?);
    for filename in [
        "report.md",
        "report.png",
        "report.html",
        "report.yml",
        "report.tsv",
    ] {
        println!("{}", display.join(filename).display());
    }

    Ok(())
}
