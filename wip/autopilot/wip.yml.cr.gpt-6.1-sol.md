# Reasoning

Stats YAML filenames omit the required `{kind}` suffix. Rename them to `{autopilot_id}_stats.yaml` and update both report formats. PNG filenames already conform.

No TODO markers appear in the supplied implementation.

# Executive summary

- Add `_stats` to YAML artifact filenames.
- Update Markdown and HTML links accordingly.
- No tests added; validation not run.

# Updates

## file://./../../../gravitle/autopilot/src/evaluate.rs

### Write stats using the specified artifact naming pattern

```rust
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
```

## file://./../../../gravitle/autopilot/src/report/mod.rs

### Point Markdown links to the renamed stats files

```rust
pub(super) fn write_report(output: &Path, results: &[Stats]) -> Result<()> {
    let mut report = String::from(include_str!("template.md"));

    for stats in results {
        let stem = format!("{}/{}", stats.test_id, stats.autopilot_id);
        writeln!(
            report,
            "\n## Case {}: {} — pilot {} ({})\n\
             \n- Result: {}; stars: {}/{}.\n\
             - Steps: {}/{}; fuel: {} booster-ticks.\n\
             - Distance: planned {:.3}; traveled {:.3}.\n\
             - Asteroid contact steps: {}.\n\
             - Simulation runtime: {:.2} ms.\n\
             - Artifacts: [YAML]({stem}_stats.yaml), \
             [path]({stem}_ship_simple.png), \
             [boosters]({stem}_booster.png), \
             [full ship]({stem}_ship_full.png).",
            stats.test_id,
            stats.test_case,
            stats.autopilot_id,
            stats.autopilot,
            if stats.success { "success" } else { "step limit" },
            stats.stars_lighted,
            stats.stars_total,
            stats.steps,
            stats.max_steps,
            stats.fuel_used,
            stats.planned_distance,
            stats.path_length,
            stats.asteroid_contact_steps,
            stats.elapsed_ms,
        )?;
    }

    let config_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/config.yml");
    let config: ReportConfig =
        serde_yaml::from_str(&fs::read_to_string(config_path)?)?;

    super::png::save_report_png(output, results, &config.colors)?;
    write_report_html(output, results, &config.colors)?;
    fs::write(output.join("report.md"), report)?;
    Ok(())
}
```

### Point HTML links to the renamed stats files

```rust
fn write_report_html(
    output: &Path,
    results: &[Stats],
    colors: &Colors,
) -> Result<()> {
    let cases: BTreeSet<&str> = results
        .iter()
        .map(|stats| stats.test_id.as_str())
        .collect();
    let pilots: Vec<&str> = results
        .iter()
        .map(|stats| stats.autopilot_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let palette = [colors.ship, colors.star_ship, colors.end_ship];
    let mut html = report_html_header(colors)?;

    write!(
        html,
        "<main class=\"comparison\" \
         style=\"grid-template-columns:repeat({},minmax(768px,1fr))\">",
        pilots.len(),
    )?;

    for case in cases {
        html.push_str("<div class=\"case-row\">");

        for (column, &pilot) in pilots.iter().enumerate() {
            let stats = results
                .iter()
                .find(|stats| {
                    stats.test_id == case && stats.autopilot_id == pilot
                })
                .ok_or("HTML report is missing a case/pilot result")?;
            let [red, green, blue] = palette[column % palette.len()];
            let stem = escape_html(&format!("{case}/{pilot}"));

            write!(
                html,
                "<section class=\"run\" \
                 style=\"--pilot:rgb({red},{green},{blue})\">\
                 <h2>Case {}: {} — pilot {} ({})</h2>\
                 <p class=\"{}\">{}; stars: {}/{}; steps: {}/{}</p>\
                 <p><a href=\"{stem}_stats.yaml\">Stats YAML</a></p>\
                 <ul class=\"metrics\">",
                escape_html(case),
                escape_html(&stats.test_case),
                escape_html(pilot),
                escape_html(stats.autopilot),
                if stats.success { "success" } else { "failure" },
                if stats.success { "Success" } else { "Step limit" },
                stats.stars_lighted,
                stats.stars_total,
                stats.steps,
                stats.max_steps,
            )?;

            let ratios = report_ratios(stats, results);
            for (index, (label, value)) in
                report_metrics(stats).into_iter().enumerate()
            {
                let measurement = match index {
                    2 | 4 => format!("{value:.3}"),
                    5 => {
                        format!("{}/{}", stats.stars_lighted, stats.stars_total)
                    }
                    _ => format!("{value:.0}"),
                };
                let percentage = ratios[index] * 100.0;

                write!(
                    html,
                    "<li>{label}: {measurement}\
                     <div class=\"bar\" title=\"{percentage:.2}% colored\">\
                     <div class=\"fill\" style=\"width:{percentage:.2}%\">\
                     </div></div></li>",
                )?;
            }

            html.push_str("</ul>");
            for (suffix, label) in [
                ("ship_simple", "Ship-center path"),
                ("booster", "Booster activation"),
                ("ship_full", "Full-ship history"),
            ] {
                write!(
                    html,
                    "<figure><figcaption>{label}</figcaption>\
                     <a href=\"{stem}_{suffix}.png\">\
                     <img src=\"{stem}_{suffix}.png\" \
                     alt=\"{label}\" loading=\"lazy\"></a></figure>",
                )?;
            }
            html.push_str("</section>");
        }

        html.push_str("</div>");
    }

    html.push_str("</main></body></html>");
    fs::write(output.join("report.html"), html)?;
    Ok(())
}
```

# Status

REVIEW