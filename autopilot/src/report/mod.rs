use super::png::{Colors, report_metrics, report_ratios};
use super::{Result, Stats};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

#[derive(serde::Deserialize)]
struct ReportConfig {
    colors: Colors,
}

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

fn report_html_header(colors: &Colors) -> Result<String> {
    let mut html = String::from(
        "<!doctype html><html lang=\"en\"><head>\
         <meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Autopilot evaluation</title><style>:root{",
    );

    for (name, [red, green, blue]) in [
        ("background", colors.background),
        ("border", colors.border),
        ("text", colors.asteroid),
        ("link", colors.ship),
        ("success", colors.start),
        ("failure", colors.end_ship),
    ] {
        write!(html, "--{name}:rgb({red},{green},{blue});")?;
    }

    html.push_str(
        "}*{box-sizing:border-box}\
         body{margin:0;padding:24px;background:var(--background);\
         color:var(--text);font:16px/1.5 system-ui,sans-serif}\
         a{color:var(--link)}\
         .comparison{display:grid;gap:16px;align-items:start}\
         .case-row{display:contents}\
         .run{padding:16px;border:1px solid var(--border);min-width:0}\
         h2{color:var(--pilot);font-size:20px}\
         .success{color:var(--success)}\
         .failure{color:var(--failure)}\
         .metrics{padding:0;list-style:none}\
         .metrics li{margin:10px 0}\
         .bar{height:12px;border:1px solid var(--border)}\
         .fill{height:100%;background:var(--pilot)}\
         figure{margin:24px 0 0}\
         img{display:block;width:100%;height:auto}\
         </style></head><body><h1>Autopilot evaluation</h1>\
         <p><a href=\"report.md\">Markdown report</a> · \
         <a href=\"report.png\">Comparison image</a></p>\
         <p>One row per test case; one column per autopilot. \
         Fuller bars are better, compared with the other pilots for that case. \
         Raw measurements are shown above each bar.</p>",
    );

    Ok(html)
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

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