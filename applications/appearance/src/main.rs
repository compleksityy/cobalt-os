//! `appearance` opens the Cobalt OS Appearance window.
//!
//! On Linux it starts the GTK 4 application. On any other platform the settings
//! model still runs, so the same values can be inspected and tested, and the
//! command says clearly why there is no window.

use std::path::PathBuf;
use std::process::ExitCode;
use system_config::SettingsStore;

const HELP: &str = "\
appearance [options]

  --settings FILE   Read and write FILE instead of the default settings location
  --print           Print every section and control, then exit
  --help, -h        Show this text
";

fn parse() -> Result<(SettingsStore, bool), String> {
    let mut store = SettingsStore::default_location();
    let mut print_only = false;
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--settings" => {
                let path = it
                    .next()
                    .map(PathBuf::from)
                    .ok_or("--settings needs a path")?;
                store = SettingsStore::new(path);
            }
            "--print" => print_only = true,
            "--help" | "-h" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok((store, print_only))
}

fn print_model(app: &appearance::AppearanceApp) {
    println!("settings: {}", app.settings_path().display());
    for section in app.model().sections() {
        println!("\n{}: {}", section.title, section.description);
        for control in &section.controls {
            println!("  {:<28} {}", control.id(), control.title());
        }
    }
}

fn main() -> ExitCode {
    let (store, print_only) = match parse() {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("appearance: {error}");
            return ExitCode::FAILURE;
        }
    };
    let app = appearance::AppearanceApp::open(store);
    if print_only {
        print_model(&app);
        return ExitCode::SUCCESS;
    }
    run_window(app)
}

#[cfg(target_os = "linux")]
fn run_window(app: appearance::AppearanceApp) -> ExitCode {
    appearance::gtk_ui::run(app)
}

#[cfg(not(target_os = "linux"))]
fn run_window(app: appearance::AppearanceApp) -> ExitCode {
    eprintln!(
        "appearance: the window needs Linux with GTK 4 and libadwaita. \
         This machine has the settings model only; use --print to see it."
    );
    print_model(&app);
    ExitCode::FAILURE
}
