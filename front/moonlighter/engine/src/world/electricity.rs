use crate::world::Kind;
use crate::world::World;
use std::collections::BTreeSet;

pub fn generate(world: &mut World) {
    for particle in &mut world.particles {
        if particle.kind == Kind::SolarPanel {
            // Capacity is resolved during equalization, after stock can leave.
            particle.electricity_qd += 1;
        }
    }
}

pub fn equalize(world: &mut World, pairs: &BTreeSet<(usize, usize)>) {
    let count = world.particles.len();
    let mut quantities: Vec<i32> = world
        .particles
        .iter()
        .map(|particle| particle.electricity_q + particle.electricity_qd)
        .collect();
    let mut remaining: Vec<i32> = world
        .particles
        .iter()
        .map(|particle| particle.electricity_q)
        .collect();

    let mut connections = vec![Vec::new(); count];
    for &(a, b) in pairs {
        let source = &world.particles[a];
        let destination = &world.particles[b];

        if a != b
            && source.electricity_c > 0
            && destination.electricity_c > 0
            && !(destination.kind == Kind::Switch && destination.activation == 0)
        {
            connections[a].push(b);
        }
    }

    let mut used = BTreeSet::new();

    loop {
        let mut route = Vec::new();

        // Always try balancing before distributing pending solar overflow.
        for overflow in [false, true] {
            let mut best: Option<(i32, bool, i32, usize, usize)> = None;

            for source in 0..count {
                if remaining[source] <= 0
                    || (overflow
                        && (world.particles[source].kind != Kind::SolarPanel
                            || quantities[source]
                                <= world.particles[source].electricity_c))
                {
                    continue;
                }

                let mut previous = vec![usize::MAX; count];
                previous[source] = source;

                let mut queue = vec![source];
                let mut cursor = 0;
                let mut destination: Option<usize> = None;

                while cursor < queue.len() {
                    let a = queue[cursor];
                    cursor += 1;

                    for &b in &connections[a] {
                        let edge = (a.min(b), a.max(b));
                        if previous[b] != usize::MAX || used.contains(&edge) {
                            continue;
                        }

                        previous[b] = a;

                        if quantities[b] < world.particles[b].electricity_c
                            && (overflow || quantities[source] - quantities[b] > 1)
                            && destination.map_or(true, |current| {
                                (quantities[b], b) < (quantities[current], current)
                            })
                        {
                            destination = Some(b);
                        }

                        // Relays supply existing stock and must first resolve
                        // any sunlight waiting above their capacity.
                        if remaining[b] > 0
                            && quantities[b] <= world.particles[b].electricity_c
                        {
                            queue.push(b);
                        }
                    }
                }

                let Some(destination) = destination else {
                    continue;
                };

                let candidate = (
                    quantities[destination],
                    quantities[source] <= world.particles[source].electricity_c,
                    -quantities[source],
                    source,
                    destination,
                );

                if best.map_or(true, |current| candidate < current) {
                    best = Some(candidate);
                    route.clear();

                    let mut b = destination;
                    while b != source {
                        let a = previous[b];
                        route.push((a, b));
                        b = a;
                    }
                }
            }

            if !route.is_empty() {
                break;
            }
        }

        if route.is_empty() {
            break;
        }

        // Downstream transfers free capacity before upstream stock arrives.
        for (a, b) in route {
            quantities[a] -= 1;
            quantities[b] += 1;
            remaining[a] -= 1;
            used.insert((a.min(b), a.max(b)));
        }
    }

    for (particle, quantity) in world.particles.iter_mut().zip(quantities) {
        // Sunlight cannot be stored when no transfer could free capacity.
        particle.electricity_qd =
            quantity.min(particle.electricity_c) - particle.electricity_q;
    }
}

pub fn apply(world: &mut World) {
    for particle in &mut world.particles {
        particle.electricity_q += particle.electricity_qd;
    }
}