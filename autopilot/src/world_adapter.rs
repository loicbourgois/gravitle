use super::{
    Kind, Particle, SHIP_PARTICLE_DIAMETER, ShipBlueprint, TestCase, UserKind,
    World,
};
use std::slice;

pub(super) fn make_world(case: &TestCase, blueprint: &ShipBlueprint) -> World {
    let mut world = World::new();

    for &(x, y, kind) in &blueprint.parts {
        world.add_particle(
            (x + case.start[0]).rem_euclid(1.0) as f32,
            (y + case.start[1]).rem_euclid(1.0) as f32,
            SHIP_PARTICLE_DIAMETER as f32,
            kind,
            UserKind::User,
        );
    }

    for &(a, b) in &blueprint.links {
        world.add_link(a, b);
    }

    for &[x, y] in &case.stars {
        world.add_particle(
            x as f32,
            y as f32,
            0.015,
            Kind::Unlighted,
            UserKind::Other,
        );
    }

    for asteroid in &case.asteroids {
        world.add_particle(
            asteroid.position[0] as f32,
            asteroid.position[1] as f32,
            asteroid.diameter as f32,
            Kind::Asteroid,
            UserKind::Other,
        );
    }

    world
}

pub(super) fn particles(world: &World) -> &[Particle] {
    // SAFETY: World owns this initialized, contiguous allocation. The returned
    // borrow prevents safe mutation or destruction of World while it is used.
    unsafe {
        slice::from_raw_parts(world.particles(), world.particles_count() as usize)
    }
}

// impl World {
//     pub(super) fn set_particle_pp(&mut self, index: u32, x: f32, y: f32) {
//         self.set_particle_pp_x(index, x);
//         self.set_particle_pp_y(index, y);
//     }
// }