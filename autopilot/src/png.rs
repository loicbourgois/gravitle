use super::{
    BoosterSnapshot, Particle, Result, ShipSnapshot, Stats, TestCase,
    ship_snapshot,
};
use ::png::{BitDepth, ColorType, Encoder};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

const IMAGE_SIZE: usize = 1024;
const PADDING: i32 = 24;
const REPORT_PANEL_HEIGHT: usize = 168;

#[derive(serde::Deserialize)]
#[expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "The HTML report shares the configured report palette."
)]
pub(super) struct Colors {
    pub(super) background: [u8; 3],
    pub(super) border: [u8; 3],
    pub(super) ship: [u8; 3],
    boost_left_on: [u8; 3],
    boost_left_off: [u8; 3],
    boost_right_on: [u8; 3],
    boost_right_off: [u8; 3],
    star: [u8; 3],
    pub(super) asteroid: [u8; 3],
    pub(super) start: [u8; 3],
    pub(super) star_ship: [u8; 3],
    pub(super) end_ship: [u8; 3],
    higher_is_better: [u8; 3],
    lower_is_better: [u8; 3],
}

pub(super) fn report_metric_color(index: usize, colors: &Colors) -> [u8; 3] {
    if index == 5 {
        colors.higher_is_better
    } else {
        colors.lower_is_better
    }
}

pub(super) enum ImageTrace<'trace> {
    Path,
    Boosters(&'trace [BoosterSnapshot]),
    FullShip {
        snapshots: &'trace [ShipSnapshot],
        transparency: f64,
        ship_period: usize,
    },
}

fn draw_report_panel(
    stats: &Stats,
    ratios: &[f64; 6],
    color: [u8; 3],
    colors: &Colors,
) -> Vec<u8> {
    let mut panel = colors.background.repeat(IMAGE_SIZE * IMAGE_SIZE);

    draw_text(
        &mut panel,
        [16, 10],
        &format!(
            "CASE {} / PILOT {} {} / {}",
            stats.test_id,
            stats.autopilot_id,
            stats.autopilot,
            if stats.success { "SUCCESS" } else { "STEP LIMIT" },
        ),
        if stats.success {
            colors.start
        } else {
            colors.end_ship
        },
    );

    for (index, (label, value)) in
        report_metrics(stats).into_iter().enumerate()
    {
        let y = 36 + index as i32 * 20;
        let text = match index {
            2 | 4 => format!("{value:.3}"),
            5 => format!("{}/{}", stats.stars_lighted, stats.stars_total),
            _ => format!("{value:.0}"),
        };

        draw_text(&mut panel, [16, y], label, colors.asteroid);
        draw_text(&mut panel, [200, y], &text, color);

        for (start, end) in [
            ([400, y + 1], [744, y + 1]),
            ([400, y + 12], [744, y + 12]),
            ([400, y + 1], [400, y + 12]),
            ([744, y + 1], [744, y + 12]),
        ] {
            draw_line(&mut panel, start, end, colors.border);
        }

        let length = (343.0 * ratios[index]).round() as i32;
        if length > 0 {
            for offset in 2..12 {
                draw_line(
                    &mut panel,
                    [401, y + offset],
                    [400 + length, y + offset],
                    report_metric_color(index, colors),
                );
            }
        }
    }

    draw_line(
        &mut panel,
        [0, REPORT_PANEL_HEIGHT as i32 - 1],
        [IMAGE_SIZE as i32 - 1, REPORT_PANEL_HEIGHT as i32 - 1],
        colors.border,
    );

    panel
}

fn draw_text(
    image: &mut [u8],
    position: [i32; 2],
    text: &str,
    color: [u8; 3],
) {
    for (index, character) in text.chars().enumerate() {
        let glyph: [u8; 7] = match character.to_ascii_uppercase() {
            'A' => [14, 17, 17, 31, 17, 17, 17],
            'B' => [30, 17, 17, 30, 17, 17, 30],
            'C' => [14, 17, 16, 16, 16, 17, 14],
            'D' => [30, 17, 17, 17, 17, 17, 30],
            'E' => [31, 16, 16, 30, 16, 16, 31],
            'F' => [31, 16, 16, 30, 16, 16, 16],
            'G' => [14, 17, 16, 23, 17, 17, 14],
            'H' => [17, 17, 17, 31, 17, 17, 17],
            'I' => [31, 4, 4, 4, 4, 4, 31],
            'J' => [7, 2, 2, 2, 18, 18, 12],
            'K' => [17, 18, 20, 24, 20, 18, 17],
            'L' => [16, 16, 16, 16, 16, 16, 31],
            'M' => [17, 27, 21, 21, 17, 17, 17],
            'N' => [17, 25, 21, 19, 17, 17, 17],
            'O' => [14, 17, 17, 17, 17, 17, 14],
            'P' => [30, 17, 17, 30, 16, 16, 16],
            'Q' => [14, 17, 17, 17, 21, 18, 13],
            'R' => [30, 17, 17, 30, 20, 18, 17],
            'S' => [15, 16, 16, 14, 1, 1, 30],
            'T' => [31, 4, 4, 4, 4, 4, 4],
            'U' => [17, 17, 17, 17, 17, 17, 14],
            'V' => [17, 17, 17, 17, 17, 10, 4],
            'W' => [17, 17, 17, 21, 21, 21, 10],
            'X' => [17, 17, 10, 4, 10, 17, 17],
            'Y' => [17, 17, 10, 4, 4, 4, 4],
            'Z' => [31, 1, 2, 4, 8, 16, 31],
            '0' => [14, 17, 19, 21, 25, 17, 14],
            '1' => [4, 12, 4, 4, 4, 4, 14],
            '2' => [14, 17, 1, 2, 4, 8, 31],
            '3' => [30, 1, 1, 14, 1, 1, 30],
            '4' => [2, 6, 10, 18, 31, 2, 2],
            '5' => [31, 16, 16, 30, 1, 1, 30],
            '6' => [14, 16, 16, 30, 17, 17, 14],
            '7' => [31, 1, 2, 4, 8, 8, 8],
            '8' => [14, 17, 17, 14, 17, 17, 14],
            '9' => [14, 17, 17, 15, 1, 1, 14],
            '.' => [0, 0, 0, 0, 0, 12, 12],
            '/' => [1, 2, 2, 4, 8, 8, 16],
            '-' => [0, 0, 0, 31, 0, 0, 0],
            ' ' => [0; 7],
            _ => [14, 17, 1, 2, 4, 0, 4],
        };

        for (row, bits) in glyph.into_iter().enumerate() {
            for column in 0..5 {
                if bits & (1 << (4 - column)) == 0 {
                    continue;
                }

                for dy in 0..2 {
                    for dx in 0..2 {
                        paint(
                            image,
                            [
                                position[0]
                                    + index as i32 * 12
                                    + column * 2
                                    + dx,
                                position[1] + row as i32 * 2 + dy,
                            ],
                            color,
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn report_metrics(stats: &Stats) -> [(&'static str, f64); 6] {
    [
        ("STEPS", f64::from(stats.steps)),
        ("FUEL", stats.fuel_used as f64),
        ("DISTANCE", stats.path_length),
        ("CONTACTS", f64::from(stats.asteroid_contact_steps)),
        ("RUNTIME MS", stats.elapsed_ms),
        ("STARS", stats.stars_lighted as f64),
    ]
}

pub(super) fn report_ratios(stats: &Stats, results: &[Stats]) -> [f64; 6] {
    std::array::from_fn(|index| {
        let value = report_metrics(stats)[index].1;
        let highest = results
            .iter()
            .filter(|candidate| candidate.test_id == stats.test_id)
            .map(|candidate| report_metrics(candidate)[index].1)
            .reduce(f64::max)
            .unwrap_or(value);

        let ratio = if index == 5 {
            if stats.stars_total > 0 {
                value / stats.stars_total as f64
            } else {
                0.0
            }
        } else if highest > 0.0 {
            value / highest
        } else {
            0.0
        };

        ratio.clamp(0.0, 1.0)
    })
}

fn project(position: [f64; 2]) -> [i32; 2] {
    let span = IMAGE_SIZE as i32 - 2 * PADDING - 1;
    [
        PADDING + (position[0] * span as f64).round() as i32,
        PADDING + ((1.0 - position[1]) * span as f64).round() as i32,
    ]
}

fn paint(image: &mut [u8], position: [i32; 2], color: [u8; 3]) {
    if (0..IMAGE_SIZE as i32).contains(&position[0])
        && (0..IMAGE_SIZE as i32).contains(&position[1])
    {
        let offset =
            (position[1] as usize * IMAGE_SIZE + position[0] as usize) * 3;
        image[offset..offset + 3].copy_from_slice(&color);
    }
}

fn paint_blended(
    image: &mut [u8],
    position: [i32; 2],
    color: [u8; 3],
    opacity: f64,
) {
    if opacity <= 0.0 {
        return;
    }

    if opacity >= 1.0 {
        paint(image, position, color);
        return;
    }

    if (0..IMAGE_SIZE as i32).contains(&position[0])
        && (0..IMAGE_SIZE as i32).contains(&position[1])
    {
        let offset =
            (position[1] as usize * IMAGE_SIZE + position[0] as usize) * 3;

        for (background, foreground) in
            image[offset..offset + 3].iter_mut().zip(color)
        {
            *background = (
                f64::from(*background) * (1.0 - opacity)
                    + f64::from(foreground) * opacity
            )
                .round() as u8;
        }
    }
}

fn draw_line(
    image: &mut [u8],
    start: [i32; 2],
    end: [i32; 2],
    color: [u8; 3],
) {
    let dx = end[0] - start[0];
    let dy = end[1] - start[1];
    let steps = dx.abs().max(dy.abs()).max(1);

    for step in 0..=steps {
        paint(
            image,
            [
                start[0] + dx * step / steps,
                start[1] + dy * step / steps,
            ],
            color,
        );
    }
}

fn draw_disc(
    image: &mut [u8],
    center: [i32; 2],
    radius: i32,
    color: [u8; 3],
) {
    for y in -radius..=radius {
        for x in -radius..=radius {
            if x * x + y * y <= radius * radius {
                paint(image, [center[0] + x, center[1] + y], color);
            }
        }
    }
}

fn draw_circle(
    image: &mut [u8],
    center: [i32; 2],
    radius: i32,
    color: [u8; 3],
    opacity: f64,
) {
    let mut x = radius;
    let mut y = 0;
    let mut error = 1 - radius;

    while y <= x {
        let offsets = [
            [x, y],
            [y, x],
            [-y, x],
            [-x, y],
            [-x, -y],
            [-y, -x],
            [y, -x],
            [x, -y],
        ];

        for (index, &[dx, dy]) in offsets.iter().enumerate() {
            if !offsets[..index].contains(&[dx, dy]) {
                paint_blended(
                    image,
                    [center[0] + dx, center[1] + dy],
                    color,
                    opacity,
                );
            }
        }

        y += 1;
        if error < 0 {
            error += 2 * y + 1;
        } else {
            x -= 1;
            error += 2 * (y - x) + 1;
        }
    }
}

fn draw_ship(
    image: &mut [u8],
    ship: &ShipSnapshot,
    color: [u8; 3],
    opacity: f64,
) {
    let scale = f64::from(IMAGE_SIZE as i32 - 2 * PADDING - 1);

    for &(position, diameter) in ship {
        draw_circle(
            image,
            project(position),
            ((diameter * 0.5 * scale).ceil() as i32).max(1),
            color,
            opacity,
        );
    }
}

fn draw_trace(
    image: &mut [u8],
    path: &[[f64; 2]],
    trace: ImageTrace<'_>,
    colors: &Colors,
) {
    match trace {
        ImageTrace::Path => {
            for segment in path.windows(2) {
                if (segment[1][0] - segment[0][0]).abs() <= 0.5
                    && (segment[1][1] - segment[0][1]).abs() <= 0.5
                {
                    draw_line(
                        image,
                        project(segment[0]),
                        project(segment[1]),
                        colors.ship,
                    );
                }
            }
        }
        ImageTrace::Boosters(snapshots) => {
            let palettes = [
                [colors.boost_left_off, colors.boost_left_on],
                [colors.boost_right_off, colors.boost_right_on],
            ];

            if let Some(first) = snapshots.first() {
                for (index, &(position, firing)) in first.iter().enumerate() {
                    draw_disc(
                        image,
                        project(position),
                        1,
                        palettes[index][usize::from(firing)],
                    );
                }
            }

            for segment in snapshots.windows(2) {
                for (index, palette) in palettes.iter().enumerate() {
                    let start = segment[0][index].0;
                    let (end, firing) = segment[1][index];
                    let color = palette[usize::from(firing)];

                    if (end[0] - start[0]).abs() <= 0.5
                        && (end[1] - start[1]).abs() <= 0.5
                    {
                        draw_line(image, project(start), project(end), color);
                    } else {
                        draw_disc(image, project(end), 1, color);
                    }
                }
            }
        }
        ImageTrace::FullShip {
            snapshots,
            transparency,
            ship_period,
        } => {
            for ship in snapshots.iter().step_by(ship_period) {
                draw_ship(image, ship, colors.ship, transparency);
            }
        }
    }
}

pub(super) fn save_report_png(
    output: &Path,
    results: &[Stats],
    colors: &Colors,
) -> Result<()> {
    if results.is_empty() {
        return Err("cannot render an empty evaluation report".into());
    }

    let cases: Vec<&str> = results
        .iter()
        .map(|stats| stats.test_id.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let pilots: Vec<&str> = results
        .iter()
        .map(|stats| stats.autopilot_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let width = IMAGE_SIZE * pilots.len();
    let cell_height = REPORT_PANEL_HEIGHT + IMAGE_SIZE;
    let height = cell_height * cases.len();
    let mut image = colors.background.repeat(width * height);
    let palette = [colors.ship, colors.star_ship, colors.end_ship];

    for stats in results {
        let row = cases
            .binary_search(&stats.test_id.as_str())
            .map_err(|index| {
                format!(
                    "report case {} is missing (insertion index {index})",
                    stats.test_id,
                )
            })?;
        let column = pilots
            .binary_search(&stats.autopilot_id)
            .map_err(|index| {
                format!(
                    "report pilot {} is missing (insertion index {index})",
                    stats.autopilot_id,
                )
            })?;
        let color = palette[column % palette.len()];
        let ratios = report_ratios(stats, results);
        let panel = draw_report_panel(stats, &ratios, color, colors);

        let source = output
            .join(&stats.test_id)
            .join(format!("{}_ship_simple.png", stats.autopilot_id));
        let mut reader =
            ::png::Decoder::new(BufReader::new(File::open(source)?))
                .read_info()?;
        let mut pixels = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut pixels)?;

        if info.width != IMAGE_SIZE as u32
            || info.height != IMAGE_SIZE as u32
            || info.color_type != ColorType::Rgb
            || info.bit_depth != BitDepth::Eight
        {
            return Err("unexpected path PNG format in report".into());
        }

        pixels.truncate(info.buffer_size());

        for (y, scanline) in panel
            .chunks_exact(IMAGE_SIZE * 3)
            .take(REPORT_PANEL_HEIGHT)
            .chain(pixels.chunks_exact(IMAGE_SIZE * 3))
            .enumerate()
        {
            let offset =
                ((row * cell_height + y) * width + column * IMAGE_SIZE) * 3;
            image[offset..offset + IMAGE_SIZE * 3].copy_from_slice(scanline);
        }
    }

    let file = BufWriter::new(File::create(output.join("report.png"))?);
    let mut encoder = Encoder::new(file, width as u32, height as u32);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&image)?;
    writer.finish()?;
    Ok(())
}

pub(super) fn save_png(
    destination: &Path,
    path: &[[f64; 2]],
    case: &TestCase,
    star_ships: &[ShipSnapshot],
    final_ship: &[Particle],
    trace: ImageTrace<'_>,
    colors: &Colors,
) -> Result<()> {
    let mut image = colors.background.repeat(IMAGE_SIZE * IMAGE_SIZE);
    let corners = [
        project([0.0, 0.0]),
        project([1.0, 0.0]),
        project([1.0, 1.0]),
        project([0.0, 1.0]),
    ];

    for index in 0..4 {
        draw_line(
            &mut image,
            corners[index],
            corners[(index + 1) % 4],
            colors.border,
        );
    }

    let scale = f64::from(IMAGE_SIZE as i32 - 2 * PADDING - 1);
    for asteroid in &case.asteroids {
        draw_disc(
            &mut image,
            project(asteroid.position),
            (asteroid.diameter * 0.5 * scale).ceil() as i32,
            colors.asteroid,
        );
    }

    draw_trace(&mut image, path, trace, colors);

    for &star in &case.stars {
        draw_disc(&mut image, project(star), 6, colors.star);
    }

    for ship in star_ships {
        draw_ship(&mut image, ship, colors.star_ship, 1.0);
    }

    if let Some(&start) = path.first() {
        let center = project(start);
        draw_line(
            &mut image,
            [center[0] - 5, center[1] - 5],
            [center[0] + 5, center[1] + 5],
            colors.start,
        );
        draw_line(
            &mut image,
            [center[0] - 5, center[1] + 5],
            [center[0] + 5, center[1] - 5],
            colors.start,
        );
    }

    draw_ship(
        &mut image,
        &ship_snapshot(final_ship),
        colors.end_ship,
        1.0,
    );

    let file = BufWriter::new(File::create(destination)?);
    let mut encoder =
        Encoder::new(file, IMAGE_SIZE as u32, IMAGE_SIZE as u32);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&image)?;
    writer.finish()?;
    Ok(())
}