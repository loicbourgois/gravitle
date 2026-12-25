use crate::world::Kind;
use crate::world::World;
use std::collections::BTreeSet;
use crate::state::State;

// The probability for dust to get into the filter
// and start clogging it.
const FILTER_PASS_PROBABILITY: f32 = 0.10;

pub fn equalize(world: &mut World, pairs: &BTreeSet<(usize, usize)>) {
    let mut remaining: Vec<i32> = world
        .particles
        .iter()
        .map(|particle| particle.moon_q)
        .collect();

    for &(a, b) in pairs {
        let source = &world.particles[a];
        let destination = &world.particles[b];

        if destination.pressure_q >= source.pressure_q
            || remaining[a] <= 0
            || destination.moon_q >= destination.moon_c
            || destination.moon_q + destination.moon_qd >= destination.moon_c
            // Captured dust remains in the filter.
            || source.kind == Kind::Filter
            || (destination.kind == Kind::Press
                && destination.state != State::LoadingMoonDust)
            || (source.kind == Kind::Press
                && source.state != State::LoadingMoonDust)
        {
            continue;
        }

        if destination.kind == Kind::Filter
            && world.rng.next_f32() >= FILTER_PASS_PROBABILITY
        {
            continue;
        }

        remaining[a] -= 1;
        world.particles[a].moon_qd -= 1;
        world.particles[b].moon_qd += 1;
    }
}

pub fn apply(world: &mut World) {
    for particle in &mut world.particles {
        particle.moon_q += particle.moon_qd;
    }
}
