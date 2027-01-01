use super::{
    Asteroid, Autopilot, ShipBlueprint, World, pilot_01_naive, pilot_02_pid,
    pilot_03_advanced, pilot_04_mistral, pilot_05_gpt, pilot_06_gemini,
    ship_state,
};

pub(super) enum Controller {
    Naive(pilot_01_naive::Controller),
    Pid(pilot_02_pid::Controller),
    Advanced(pilot_03_advanced::Controller),
    Mistral(pilot_04_mistral::Controller),
    Gpt(pilot_05_gpt::Controller),
    Gemini(pilot_06_gemini::Controller),
}

impl Controller {
    pub(super) fn new(autopilot: Autopilot) -> Self {
        match autopilot {
            Autopilot::Naive => Self::Naive(pilot_01_naive::Controller::new()),
            Autopilot::Pid => Self::Pid(pilot_02_pid::Controller::new()),
            Autopilot::Advanced => {
                Self::Advanced(pilot_03_advanced::Controller::new())
            }
            Autopilot::Mistral => {
                Self::Mistral(pilot_04_mistral::Controller::new())
            }
            Autopilot::Gpt => {
                Self::Gpt(pilot_05_gpt::Controller::new())
            }
            Autopilot::Gemini => {
                Self::Gemini(pilot_06_gemini::Controller::new())
            }
        }
    }

    pub(super) fn reset(&mut self) {
        match self {
            Self::Naive(controller) => controller.reset(),
            Self::Pid(controller) => controller.reset(),
            Self::Advanced(controller) => controller.reset(),
            Self::Mistral(controller) => controller.reset(),
            Self::Gpt(controller) => controller.reset(),
            Self::Gemini(controller) => controller.reset(),
        }
    }

    pub(super) fn plan_route(
        &self,
        start: [f64; 2],
        stars: &[[f64; 2]],
    ) -> (f64, Vec<usize>) {
        let remaining: Vec<usize> = (0..stars.len()).collect();

        match self {
            Self::Naive(_) => {
                pilot_01_naive::shortest_route(start, stars, &remaining)
            }
            Self::Pid(_) => {
                pilot_02_pid::shortest_route(start, stars, &remaining)
            }
            Self::Advanced(_) => {
                pilot_03_advanced::shortest_route(start, stars, &remaining)
            }
            Self::Mistral(_) => {
                pilot_04_mistral::shortest_route(start, stars)
            }
            Self::Gpt(_) => {
                pilot_05_gpt::shortest_route(start, stars)
            }
            Self::Gemini(_) => {
                pilot_06_gemini::shortest_route(start, stars)
            }
        }
    }

    pub(super) fn command(
        &mut self,
        world: &World,
        blueprint: &ShipBlueprint,
        target: [f64; 2],
        asteroids: &[Asteroid],
        ship_radius: f64,
    ) -> [bool; 2] {
        let state = ship_state(world, blueprint);

        match self {
            Self::Naive(controller) => {
                controller.command(&state, target, asteroids, ship_radius)
            }
            Self::Pid(controller) => {
                controller.command(&state, target, asteroids, ship_radius)
            }
            Self::Advanced(controller) => {
                controller.command(
                    world,
                    blueprint,
                    target,
                    asteroids,
                    ship_radius,
                )
            }
            Self::Mistral(controller) => {
                controller.command(world, blueprint, target, asteroids, ship_radius)
            }
            Self::Gpt(controller) => {
                controller.command(
                    world,
                    blueprint,
                    target,
                    asteroids,
                    ship_radius,
                )
            }
            Self::Gemini(controller) => {
                controller.command(world, blueprint, target, asteroids, ship_radius)
            }
        }
    }
}