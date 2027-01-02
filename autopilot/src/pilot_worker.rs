use super::point::Point;
use super::{
    Autopilot, Controller, Kind, Particle, Result, ShipBlueprint, TestCase,
    UserKind, World, load_ship, make_world, particles, ship_state,
};
use serde::{Deserialize, Serialize};
use std::io::{BufRead as _, BufReader, BufWriter, Write as _};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

type Plan = (f64, Vec<usize>);

struct Process {
    child: Child,
    requests: Option<Sender<StepRequest>>,
    replies: Receiver<std::result::Result<StepReply, String>>,
    io: Option<JoinHandle<()>>,
}

#[derive(Serialize, Deserialize)]
struct StepRequest {
    case: TestCase,
    world: WorldFrame,
    plan: Option<Plan>,
    ship_radius: f64,
}

#[derive(Serialize, Deserialize)]
struct StepReply {
    command: [bool; 2],
    plan: Plan,
}

#[derive(Serialize, Deserialize)]
struct WorldFrame {
    step: u32,
    victory: u8,
    victory_duration: Option<u32>,
    victory_fuel_used: Option<u32>,
    victory_end: Option<u32>,
    move_start: Option<u32>,
    particles: Vec<ParticleFrame>,
}

#[derive(Serialize, Deserialize)]
struct ParticleFrame {
    idx: u32,
    diameter: f32,
    points: [[f32; 2]; 8],
    collision_response_count: u32,
    activated: u32,
    activated_previous: u32,
    kind: u32,
    user_kind: u32,
    padding: u32,
}

pub(super) struct PilotWorker {
    autopilot: Autopilot,
    budget: Duration,
    process: Option<Process>,
    plan: Option<Plan>,
    aborted_steps: u32,
}

impl PilotWorker {
    pub(super) fn new(autopilot: Autopilot, budget: Duration) -> Self {
        Self {
            autopilot,
            budget,
            process: None,
            plan: None,
            aborted_steps: 0,
        }
    }

    pub(super) fn plan(&self) -> Option<&Plan> {
        self.plan.as_ref()
    }

    pub(super) fn aborted_steps(&self) -> u32 {
        self.aborted_steps
    }

    pub(super) fn command(
        &mut self,
        world: &World,
        case: &TestCase,
        ship_radius: f64,
    ) -> Result<[bool; 2]> {
        if self.process.is_none() {
            self.process = Some(Process::spawn(self.autopilot)?);
        }

        let started = Instant::now();
        let request = StepRequest {
            case: case.clone(),
            world: WorldFrame::capture(world),
            plan: self.plan.clone(),
            ship_radius,
        };

        // Controller work must not begin after request preparation
        // exhausts the response budget.
        if started.elapsed() >= self.budget {
            self.aborted_steps += 1;
            self.process.take();
            return Ok([false; 2]);
        }

        let process = self.process.as_ref().ok_or("missing pilot process")?;

        process
            .requests
            .as_ref()
            .ok_or("missing pilot request channel")?
            .send(request)
            .map_err(|error| format!("pilot request channel closed: {error}"))?;

        let reply = process
            .replies
            .recv_timeout(self.budget.saturating_sub(started.elapsed()));

        // Reject all late replies, including worker errors.
        if started.elapsed() >= self.budget {
            self.aborted_steps += 1;
            self.process.take();
            return Ok([false; 2]);
        }

        match reply {
            Ok(Ok(reply)) => {
                self.plan = Some(reply.plan);
                Ok(reply.command)
            }
            Err(RecvTimeoutError::Timeout) => {
                self.aborted_steps += 1;
                self.process.take();
                Ok([false; 2])
            }
            Ok(Err(message)) => {
                self.process.take();
                Err(message.into())
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.process.take();
                Err("pilot reply channel closed".into())
            }
        }
    }
}

impl Process {
    fn spawn(autopilot: Autopilot) -> Result<Self> {
        let child = Command::new(std::env::current_exe()?)
            .args(["--pilot-worker", autopilot.id()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;

        let (request_tx, request_rx) = mpsc::channel::<StepRequest>();
        let (reply_tx, reply_rx) =
            mpsc::channel::<std::result::Result<StepReply, String>>();

        let mut process = Self {
            child,
            requests: None,
            replies: reply_rx,
            io: None,
        };

        let input = process
            .child
            .stdin
            .take()
            .ok_or("missing worker stdin")?;
        let output = process
            .child
            .stdout
            .take()
            .ok_or("missing worker stdout")?;
        let mut input = BufWriter::new(input);
        let mut output = BufReader::new(output);
        let mut line = String::new();

        if output.read_line(&mut line)? == 0 {
            return Err("pilot worker exited before readiness".into());
        }
        if line != "ready\n" {
            return Err("invalid pilot worker readiness handshake".into());
        }

        let io = thread::spawn(move || {
            while let Ok(request) = request_rx.recv() {
                let result = (|| -> std::result::Result<StepReply, String> {
                    serde_json::to_writer(&mut input, &request)
                        .map_err(|error| error.to_string())?;
                    input
                        .write_all(b"\n")
                        .map_err(|error| error.to_string())?;
                    input.flush().map_err(|error| error.to_string())?;

                    line.clear();
                    if output
                        .read_line(&mut line)
                        .map_err(|error| error.to_string())?
                        == 0
                    {
                        return Err("pilot worker closed stdout".to_owned());
                    }

                    serde_json::from_str(&line)
                        .map_err(|error| error.to_string())
                })();

                let failed = result.is_err();
                if reply_tx.send(result).is_err() || failed {
                    break;
                }
            }
        });

        process.requests = Some(request_tx);
        process.io = Some(io);
        Ok(process)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.requests.take();
        drop(self.child.kill());
        drop(self.child.wait());

        if let Some(io) = self.io.take() {
            drop(io.join());
        }
    }
}

pub(super) fn run(id: &str) -> Result<()> {
    let autopilot = match id {
        "01" => Autopilot::Naive,
        "02" => Autopilot::Pid,
        "03" => Autopilot::Advanced,
        "04" => Autopilot::Mistral,
        "05" => Autopilot::Gpt,
        "06" => Autopilot::Gemini,
        _ => return Err("unknown worker pilot ID".into()),
    };

    let input = std::io::stdin();
    let output = std::io::stdout();
    let mut output = BufWriter::new(output.lock());

    // Process initialization is complete. Blueprint loading and all
    // controller work remain deferred until a timed request arrives.
    output.write_all(b"ready\n")?;
    output.flush()?;

    let mut line = String::new();
    let mut blueprint: Option<ShipBlueprint> = None;
    let mut controller: Option<Controller> = None;
    let mut previous_target = None;

    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(());
        }

        let request: StepRequest = serde_json::from_str(&line)?;

        if blueprint.is_none() {
            blueprint = Some(load_ship()?);
        }
        let blueprint = blueprint.as_ref().ok_or("missing worker blueprint")?;
        let controller =
            controller.get_or_insert_with(|| Controller::new(autopilot));
        let world = request.world.restore(&request.case, blueprint)?;

        let plan = request.plan.unwrap_or_else(|| {
            controller.plan_route(
                ship_state(&world, blueprint).center,
                &request.case.stars,
            )
        });

        let target = plan.1.iter().copied().find(|&index| {
            particles(&world)[blueprint.parts.len() + index].kind
                == Kind::Unlighted
        });

        let command = if let Some(target) = target {
            if previous_target != Some(target) {
                controller.reset();
                previous_target = Some(target);
            }

            controller.command(
                &world,
                blueprint,
                request.case.stars[target],
                &request.case.asteroids,
                request.ship_radius,
            )
        } else {
            [false; 2]
        };

        serde_json::to_writer(&mut output, &StepReply { command, plan })?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
}

impl WorldFrame {
    fn capture(world: &World) -> Self {
        Self {
            step: world.step,
            victory: world.victory,
            victory_duration: world.victory_duration,
            victory_fuel_used: world.victory_fuel_used,
            victory_end: world.victory_end,
            move_start: world.move_start,
            particles: particles(world)
                .iter()
                .map(ParticleFrame::capture)
                .collect(),
        }
    }

    fn restore(
        self,
        case: &TestCase,
        blueprint: &ShipBlueprint,
    ) -> Result<World> {
        let restored_particles = self
            .particles
            .into_iter()
            .map(ParticleFrame::restore)
            .collect::<Result<Vec<_>>>()?;

        // Rebuild blueprint links and their lookup set before restoring particles.
        let mut world = make_world(case, blueprint);
        super::world::restore_particles(&mut world, restored_particles);

        world.step = self.step;
        world.victory = self.victory;
        world.victory_duration = self.victory_duration;
        world.victory_fuel_used = self.victory_fuel_used;
        world.victory_end = self.victory_end;
        world.move_start = self.move_start;

        Ok(world)
    }
}

impl ParticleFrame {
    fn capture(particle: &Particle) -> Self {
        Self {
            idx: particle.idx,
            diameter: particle.diameter,
            points: [
                particle.p,
                particle.pp,
                particle.np,
                particle.dp,
                particle.direction,
                particle.dv,
                particle.link_response,
                particle.collision_response,
            ]
            .map(|point| [point.x, point.y]),
            collision_response_count: particle.collision_response_count,
            activated: particle.activated,
            activated_previous: particle.activated_previous,
            kind: particle.kind as u32,
            user_kind: particle.user_kind as u32,
            padding: particle.padding,
        }
    }

    fn restore(self) -> Result<Particle> {
        let kind = [
            Kind::Armor,
            Kind::Booster,
            Kind::Core,
            Kind::Headlight,
            Kind::Asteroid,
            Kind::Unlighted,
            Kind::Lighted,
        ]
        .into_iter()
        .find(|kind| *kind as u32 == self.kind)
        .ok_or("unsupported worker particle kind")?;

        let user_kind = [UserKind::User, UserKind::Ghost, UserKind::Other]
            .into_iter()
            .find(|candidate| *candidate as u32 == self.user_kind)
            .ok_or("unsupported worker user kind")?;

        let [
            p,
            pp,
            np,
            dp,
            direction,
            dv,
            link_response,
            collision_response,
        ] = self.points.map(|[x, y]| Point { x, y });

        Ok(Particle {
            idx: self.idx,
            diameter: self.diameter,
            p,
            pp,
            np,
            dp,
            direction,
            dv,
            link_response,
            collision_response,
            collision_response_count: self.collision_response_count,
            activated: self.activated,
            activated_previous: self.activated_previous,
            kind,
            user_kind,
            padding: self.padding,
        })
    }
}