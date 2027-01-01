use super::maths::torus_delta;
use super::{Kind, Particle, Result, World, particles};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Diameter of each ship particle, not the overall ship.
pub(super) const SHIP_PARTICLE_DIAMETER: f64 = 0.0125;

pub(super) type ShipSnapshot = Vec<([f64; 2], f64)>;
pub(super) type BoosterSnapshot = [([f64; 2], bool); 2];

pub(super) fn ship_snapshot(ship: &[Particle]) -> ShipSnapshot {
    ship.iter()
        .map(|particle| {
            (
                [
                    f64::from(particle.p.x),
                    f64::from(particle.p.y),
                ],
                f64::from(particle.diameter),
            )
        })
        .collect()
}

pub(super) fn ship_state(
    world: &World,
    blueprint: &ShipBlueprint,
) -> ShipState {
    let ship = &particles(world)[..blueprint.parts.len()];
    let anchor = [ship[0].p.x as f64, ship[0].p.y as f64];
    let relative = |index: usize| {
        [
            torus_delta(ship[index].p.x as f64 - anchor[0]),
            torus_delta(ship[index].p.y as f64 - anchor[1]),
        ]
    };

    let mut center = anchor;
    for index in 0..ship.len() {
        let position = relative(index);
        center[0] += position[0] / ship.len() as f64;
        center[1] += position[1] / ship.len() as f64;
    }
    center[0] = center[0].rem_euclid(1.0);
    center[1] = center[1].rem_euclid(1.0);

    let mut forward = [0.0; 2];
    for &index in &blueprint.headlights {
        let position = relative(index);
        forward[0] += position[0] / blueprint.headlights.len() as f64;
        forward[1] += position[1] / blueprint.headlights.len() as f64;
    }
    for index in blueprint.boosters {
        let position = relative(index as usize);
        forward[0] -= position[0] * 0.5;
        forward[1] -= position[1] * 0.5;
    }

    ShipState {
        center,
        heading: forward[0].atan2(forward[1]),
    }
}

#[expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "Ship state is shared with the parent and pilot modules."
)]
pub(super) struct ShipState {
    pub(super) center: [f64; 2],
    pub(super) heading: f64,
}

#[expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "Blueprint data is shared directly with the parent autopilot modules."
)]
pub(super) struct ShipBlueprint {
    pub(super) parts: Vec<(f64, f64, Kind)>,
    pub(super) links: Vec<(u32, u32)>,
    pub(super) boosters: [u32; 2],
    pub(super) headlights: Vec<usize>,
}

pub(super) fn load_ship() -> Result<ShipBlueprint> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../blueprint/ship.txt");
    let source = fs::read_to_string(path)?;
    let mut parts: Vec<(f64, f64, Kind)> = Vec::new();
    let mut cells = HashMap::new();
    let mut markers = Vec::new();
    let mut boosters = [None; 2];
    let mut headlights = Vec::new();

    for (row, line) in source.lines().enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }

        for (column, _) in line.bytes().enumerate() {
            let token = &line.as_bytes()[column..];
            let index = parts.len() as u32;
            let kind = match token {
                [b'a', b'a', ..] => Kind::Armor,
                [b'c', b'c', ..] => Kind::Core,
                [b'h', b'l', ..] => {
                    headlights.push(index as usize);
                    Kind::Headlight
                }
                [b'b', binding, ..] => {
                    let side = match *binding {
                        b's' => 0,
                        b'd' => 1,
                        _ => return Err("unsupported ship booster binding".into()),
                    };
                    if boosters[side].replace(index).is_some() {
                        return Err("duplicate ship booster binding".into());
                    }
                    Kind::Booster
                }
                [b'b'] => return Err("ship booster is missing its binding".into()),
                [b'\\', ..] | [b'/', ..] => {
                    markers.push((token[0], column as isize, row as isize));
                    continue;
                }
                [b'-', b'-', b'-', b'-', ..] => {
                    markers.push((b'-', column as isize, row as isize));
                    continue;
                }
                _ => continue,
            };

            cells.insert((column as isize, row as isize), index);
            parts.push((
                column as f64 / 6.0 * SHIP_PARTICLE_DIAMETER,
                -(row as f64) * SHIP_PARTICLE_DIAMETER * 3.0_f64.sqrt() / 4.0,
                kind,
            ));
        }
    }

    if parts.is_empty() || headlights.is_empty() {
        return Err("ship blueprint requires particles and headlights".into());
    }

    let boosters = [
        boosters[0].ok_or("ship blueprint requires a bs booster")?,
        boosters[1].ok_or("ship blueprint requires a bd booster")?,
    ];

    let mut links = Vec::new();
    for (kind, x, y) in markers {
        let (a, b) = match kind {
            b'/' => ((x + 1, y - 1), (x - 2, y + 1)),
            b'\\' => ((x - 2, y - 1), (x + 1, y + 1)),
            b'-' => ((x - 2, y), (x + 4, y)),
            _ => unreachable!(),
        };
        let a = *cells.get(&a).ok_or("ship link has a missing endpoint")?;
        let b = *cells.get(&b).ok_or("ship link has a missing endpoint")?;
        links.push((a, b));
    }

    let count = parts.len() as f64;
    let center = [
        parts.iter().map(|part| part.0).sum::<f64>() / count,
        parts.iter().map(|part| part.1).sum::<f64>() / count,
    ];
    for (x, y, _) in &mut parts {
        *x -= center[0];
        *y -= center[1];
    }

    Ok(ShipBlueprint {
        parts,
        links,
        boosters,
        headlights,
    })
}