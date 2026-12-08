//! `desktop-shell` draws the shell surfaces to PNG or writes the layout as JSON.
//!
//! This is the headless form of the shell. It uses the same layout and drawing
//! code that the session host uses, so a review of the PNG is a review of the
//! real output.

use std::process::ExitCode;
use system_config::SettingsStore;
use system_theme::{GlassPreset, Rgba, ThemeMode};
use system_ui::Canvas;

struct Args {
    out: String,
    launcher_out: Option<String>,
    json: Option<String>,
    width: u32,
    height: u32,
    scale: f32,
    settings_path: Option<String>,
    preset: Option<String>,
    accent: Option<String>,
    mode: Option<ThemeMode>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            out: "out/desktop.png".into(),
            launcher_out: None,
            json: None,
            width: 1920,
            height: 1080,
            scale: 1.0,
            settings_path: None,
            preset: None,
            accent: None,
            mode: None,
        }
    }
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--out" => args.out = value()?,
            "--launcher-out" => args.launcher_out = Some(value()?),
            "--json" => args.json = Some(value()?),
            "--settings" => args.settings_path = Some(value()?),
            "--width" => args.width = value()?.parse().map_err(|_| "bad width")?,
            "--height" => args.height = value()?.parse().map_err(|_| "bad height")?,
            "--scale" => args.scale = value()?.parse().map_err(|_| "bad scale")?,
            "--preset" => args.preset = Some(value()?),
            "--accent" => args.accent = Some(value()?),
            "--mode" => {
                args.mode = Some(match value()?.as_str() {
                    "light" => ThemeMode::Light,
                    "dark" => ThemeMode::Dark,
                    "auto" => ThemeMode::Auto,
                    other => return Err(format!("unknown mode: {other}")),
                })
            }
            "--help" | "-h" => {
                println!(
                    "desktop-shell [--out FILE] [--launcher-out FILE] [--json FILE]\n\
                     \x20              [--width N] [--height N] [--scale N]\n\
                     \x20              [--settings FILE] [--preset NAME] [--accent #RRGGBB]\n\
                     \x20              [--mode light|dark|auto]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(args)
}

/// UTC clock from the system time. Time-zone handling belongs to the session,
/// which will send a local time string instead.
fn utc_clock() -> (String, String) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86_400;
    let minutes_of_day = (secs % 86_400) / 60;
    let clock = format!("{:02}:{:02}", minutes_of_day / 60, minutes_of_day % 60);
    // Days since 1970-01-01, converted with a civil-from-days algorithm.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let weekdays = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    let date = format!(
        "{} {} {} {}",
        weekdays[(days % 7) as usize],
        d,
        months[(m - 1) as usize],
        year
    );
    (clock, date)
}

fn run() -> Result<(), String> {
    let args = parse_args()?;

    let mut settings = match &args.settings_path {
        Some(path) => SettingsStore::new(path).load().map_err(|e| e.to_string())?,
        None => SettingsStore::default_location().load().unwrap_or_default(),
    };

    if let Some(preset) = &args.preset {
        let preset = GlassPreset::from_id(preset)
            .ok_or_else(|| format!("unknown glass preset: {preset}"))?;
        settings.appearance.preset = preset.id().to_string();
        settings.appearance.glass = preset.params();
    }
    if let Some(accent) = &args.accent {
        settings.appearance.accent =
            Rgba::from_hex(accent).map_err(|e| format!("bad accent colour: {e}"))?;
    }
    if let Some(mode) = args.mode {
        settings.appearance.mode = mode;
    }
    settings = settings.clamped();
    let theme = settings.theme(true);

    let (clock, date) = utc_clock();
    let model = shell::ShellModel::with_defaults(clock, date);

    let mut canvas = Canvas::with_scale(args.width, args.height, args.scale);
    let layout = shell::render_desktop(&mut canvas, &theme, &settings, &model);
    canvas.save_png(&args.out)?;
    println!("wrote {}", args.out);

    if let Some(path) = &args.launcher_out {
        let mut canvas = Canvas::with_scale(args.width, args.height, args.scale);
        shell::render_launcher(&mut canvas, &theme, &settings, &model);
        canvas.save_png(path)?;
        println!("wrote {path}");
    }

    if let Some(path) = &args.json {
        if let Some(parent) = std::path::Path::new(path).parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let rect = |r: &system_ui::Rect| serde_json::json!({ "x": r.x, "y": r.y, "width": r.w, "height": r.h });
        let doc = serde_json::json!({
            "width": args.width,
            "height": args.height,
            "mode": theme.mode,
            "accent": theme.palette.accent.to_hex(),
            "panel": rect(&layout.panel),
            "dock": rect(&layout.dock),
            "dock_icons": layout.dock_icons.iter().map(rect).collect::<Vec<_>>(),
            "widget": rect(&layout.widget),
            "notification": rect(&layout.notification),
            "launcher": rect(&layout.launcher),
        });
        std::fs::write(
            path,
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        println!("wrote {path}");
    }

    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("desktop-shell: {e}");
            ExitCode::FAILURE
        }
    }
}
