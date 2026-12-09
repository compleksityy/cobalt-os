//! `cobalt-session` starts the Cobalt OS desktop.
//!
//! On a Fedora Wayland session it creates one layer-shell surface per shell
//! component and forwards pointer and key input. On any other machine, or with
//! `--headless`, it draws the same surfaces to PNG files and reports what it
//! did, so the desktop can be reviewed without a compositor.
//!
//! The headless mode is a review and test tool. It drives the session with
//! scripted input, and its report says so. It is not proof that a real Wayland
//! session works.

use session_host::{
    AppCatalog, CatalogEntry, HeadlessHost, KeyEvent, NamedKey, Point, PointerButton, PointerEvent,
    Session,
};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;
use system_config::{Settings, SettingsStore};

/// A command for an already running session, sent over its control socket.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CommandLine {
    Toggle,
    Quit,
}

struct Args {
    command: Option<CommandLine>,
    headless: bool,
    out: PathBuf,
    settings: Option<PathBuf>,
    width: Option<f32>,
    height: Option<f32>,
    scale: Option<f32>,
    demo_apps: bool,
    scripted_input: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            command: None,
            headless: false,
            out: PathBuf::from("out/session"),
            settings: None,
            width: None,
            height: None,
            scale: None,
            demo_apps: false,
            scripted_input: true,
        }
    }
}

const HELP: &str = "\
cobalt-session [options]

  --headless          Draw the surfaces to PNG instead of using the compositor
  --out DIR           Where to write the PNG files and report.json (out/session)
  --settings FILE     Read settings from FILE instead of the default location
  --width N           Screen width in logical pixels (the output, or 1920)
  --height N          Screen height in logical pixels (the output, or 1080)
  --scale N           Device pixel ratio (the output, or 1.0)
  --demo-apps         Use a temporary application catalog, for a preview
  --no-scripted-input Do not feed the preview session any input
  --toggle            Ask the running session to open or close its launcher
  --quit              Ask the running session to stop
  --help, -h          Show this text
  --version           Show the version
";

fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--headless" => args.headless = true,
            "--out" => args.out = PathBuf::from(value()?),
            "--settings" => args.settings = Some(PathBuf::from(value()?)),
            "--width" => args.width = Some(value()?.parse().map_err(|_| "bad width")?),
            "--height" => args.height = Some(value()?.parse().map_err(|_| "bad height")?),
            "--scale" => args.scale = Some(value()?.parse().map_err(|_| "bad scale")?),
            "--demo-apps" => args.demo_apps = true,
            "--no-scripted-input" => args.scripted_input = false,
            "--toggle" => args.command = Some(CommandLine::Toggle),
            "--quit" => args.command = Some(CommandLine::Quit),
            "--version" => {
                println!("cobalt-session {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if args.width.is_some() != args.height.is_some() {
        return Err("--width and --height must be given together".into());
    }
    if let (Some(width), Some(height)) = (args.width, args.height) {
        if width < 320.0 || height < 240.0 {
            return Err("the screen must be at least 320 by 240 logical pixels".into());
        }
    }
    Ok(args)
}

fn load_settings(path: Option<&PathBuf>) -> (Settings, SettingsStore) {
    let store = match path {
        Some(path) => SettingsStore::new(path),
        None => SettingsStore::default_location(),
    };
    let settings = store.load().unwrap_or_else(|error| {
        eprintln!(
            "cobalt-session: cannot read {}: {error}. Using defaults.",
            store.path().display()
        );
        Settings::default()
    });
    (settings, store)
}

fn clock_now() -> (String, String) {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    system_core::format_utc(seconds)
}

/// A catalog built from real desktop files that point at this binary.
///
/// It exists so the preview can show a filled launcher without pretending an
/// application is installed. Every entry can be started.
fn demo_catalog() -> Result<(AppCatalog, PathBuf), String> {
    let dir = std::env::temp_dir().join(format!("cobalt-session-preview-{}", std::process::id()));
    let apps = dir.join("applications");
    std::fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().replace('"', "");
    let entries = [
        ("org.cmplx.Files", "Files", "System"),
        ("org.cmplx.Terminal", "Terminal", "System"),
        ("org.cmplx.Settings", "Settings", "System"),
        ("org.cmplx.Appearance", "Appearance", "Personalisation"),
        ("org.cmplx.Software", "Software", "System"),
        ("com.valvesoftware.Steam", "Steam", "Gaming"),
    ];
    for (id, name, category) in entries {
        let text = format!(
            "[Desktop Entry]\nType=Application\nName={name}\nExec=\"{exe}\" --version\nCategories={category};\n"
        );
        std::fs::write(apps.join(format!("{id}.desktop")), text).map_err(|e| e.to_string())?;
    }
    let catalog = AppCatalog::scan_paths(std::slice::from_ref(&apps));
    Ok((catalog, dir))
}

fn describe(catalog: &AppCatalog) -> String {
    let entries: Vec<&CatalogEntry> = catalog.entries().iter().collect();
    let mut lines = String::new();
    for entry in entries {
        let state = if entry.available() {
            "launchable"
        } else {
            "no command"
        };
        lines.push_str(&format!(
            "  {:<34} {:<20} {state}\n",
            entry.name, entry.category
        ));
    }
    lines
}

/// Feed the session a short scripted interaction and record what happened.
fn scripted_input(session: &mut Session<HeadlessHost>) -> Result<Vec<String>, String> {
    let mut log = Vec::new();
    let mut now = 0u64;

    session
        .handle_key(KeyEvent::named(NamedKey::Super), now)
        .map_err(|e| e.to_string())?;
    now += 16;
    for c in "ter".chars() {
        session
            .handle_key(KeyEvent::character(c), now)
            .map_err(|e| e.to_string())?;
        now += 16;
    }
    log.push(format!(
        "launcher open: query {:?}, {} result(s), selected {:?}",
        session.launcher().query(),
        session.launcher().results().len(),
        session.launcher().selected()
    ));
    // Draw the launcher while the animation is still running, then settle it.
    session.render().map_err(|e| e.to_string())?;
    session.tick(now + 400).map_err(|e| e.to_string())?;
    session.render().map_err(|e| e.to_string())?;

    let hover = session.layout().notification;
    session
        .handle_pointer(
            PointerEvent::Move {
                at: Point::new(hover.center_x(), hover.center_y()),
            },
            now,
        )
        .map_err(|e| e.to_string())?;
    now += 16;
    session
        .handle_key(KeyEvent::named(NamedKey::Escape), now)
        .map_err(|e| e.to_string())?;
    now += 400;
    session.tick(now).map_err(|e| e.to_string())?;
    session.render().map_err(|e| e.to_string())?;
    log.push(format!(
        "launcher closed: open = {}, surfaces = {:?}",
        session.launcher().is_open(),
        session.active_surfaces()
    ));

    // A click on the dock icon starts the first pinned application.
    let dock = session.layout().dock_icons.first().copied();
    if let Some(icon) = dock {
        let out = session
            .handle_pointer(
                PointerEvent::Press {
                    button: PointerButton::Left,
                    at: Point::new(icon.center_x(), icon.center_y()),
                },
                now,
            )
            .map_err(|e| e.to_string())?;
        log.push(format!("dock click: {:?}", out.actions));
        session.render().map_err(|e| e.to_string())?;
    }
    Ok(log)
}

fn run_headless(args: &Args) -> Result<(), String> {
    let width = args.width.unwrap_or(1920.0);
    let height = args.height.unwrap_or(1080.0);
    let scale = args.scale.unwrap_or(1.0);
    let started = Instant::now();
    let (settings, store) = load_settings(args.settings.as_ref());
    let (catalog, demo_dir) = if args.demo_apps {
        let (catalog, dir) = demo_catalog()?;
        (catalog, Some(dir))
    } else {
        (AppCatalog::scan(), None)
    };

    let host = HeadlessHost::preview().with_dir(&args.out);
    let mut session =
        Session::new(host, settings, catalog, (width, height), scale).without_spawning();
    session
        .notify(
            "Cobalt OS",
            "Session started",
            "Press Super to open applications.",
        )
        .map_err(|e| e.to_string())?;
    let (clock, date) = clock_now();
    session.set_clock(clock.clone(), date.clone());
    session.start().map_err(|e| e.to_string())?;

    let first = Instant::now();
    let drawn = session.render().map_err(|e| e.to_string())?;
    let first_ms = first.elapsed().as_secs_f64() * 1000.0;

    let mut log = Vec::new();
    if args.scripted_input {
        log = scripted_input(&mut session)?;
    }

    let report = serde_json::json!({
        "host": "headless",
        "input": if args.scripted_input { "scripted" } else { "none" },
        "state": session.state().id(),
        "screen": { "width": width, "height": height, "scale": scale },
        "clock": { "time": clock, "date": date },
        "settings_path": store.path().display().to_string(),
        "catalog": if args.demo_apps { "preview fixture" } else { "installed applications" },
        "applications": catalog_text(&session),
        "session": session.report(),
        "measurements": {
            "first_render_ms": first_ms,
            "surfaces_drawn_first": drawn,
            "wall_time_ms": started.elapsed().as_secs_f64() * 1000.0,
            "surface_bytes": session.host().total_surface_bytes(),
            "wallpaper_cache_bytes": session.wallpaper_bytes(),
        },
        "scripted_steps": log,
    });
    std::fs::create_dir_all(&args.out).map_err(|e| e.to_string())?;
    let report_path = args.out.join("report.json");
    std::fs::write(
        &report_path,
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    let surfaces = session.active_surfaces();
    println!("cobalt-session {}", env!("CARGO_PKG_VERSION"));
    println!(
        "host: headless preview (surfaces written to {})",
        args.out.display()
    );
    println!("screen: {width} x {height} at scale {scale}");
    println!("applications:");
    print!("{}", describe(session.catalog()));
    println!(
        "surfaces: {:?}",
        surfaces.iter().map(|r| r.id()).collect::<Vec<_>>()
    );
    for (i, line) in log.iter().enumerate() {
        println!("scripted step {}: {line}", i + 1);
    }
    if let Some(dir) = demo_dir {
        let _ = std::fs::remove_dir_all(dir);
    }
    let closed = session.shutdown().map_err(|e| e.to_string())?;
    println!("shutdown: {:?}", closed.actions);
    println!("wrote {}", report_path.display());
    Ok(())
}

fn catalog_text(session: &Session<HeadlessHost>) -> serde_json::Value {
    serde_json::json!({
        "total": session.catalog().len(),
        "launchable": session.catalog().available().len(),
        "entries": session
            .catalog()
            .entries()
            .iter()
            .map(|e| serde_json::json!({
                "id": e.app_id,
                "name": e.name,
                "category": e.category,
                "command": e.exec,
            }))
            .collect::<Vec<_>>(),
    })
}

/// Send a command to the session that is already running.
///
/// This is how a compositor shortcut reaches the desktop: the compositor owns
/// the key binding and runs `cobalt-session --toggle`.
fn send_command(command: CommandLine) -> Result<(), String> {
    #[cfg(unix)]
    {
        use session_host::control::{send, Command};
        let command = match command {
            CommandLine::Toggle => Command::Toggle,
            CommandLine::Quit => Command::Quit,
        };
        let answer = send(command)?;
        if answer == "ok" {
            println!("{answer}");
            Ok(())
        } else {
            // A new session may answer with a word this binary does not know.
            Err(format!("the session answered {answer:?}"))
        }
    }
    #[cfg(not(unix))]
    {
        let _ = command;
        Err("the control channel uses Unix sockets and needs Linux".into())
    }
}

fn run(args: &Args) -> Result<(), String> {
    if let Some(command) = args.command {
        return send_command(command);
    }
    if args.headless {
        return run_headless(args);
    }

    #[cfg(target_os = "linux")]
    {
        let (settings, store) = load_settings(args.settings.as_ref());
        let (catalog, demo_dir) = if args.demo_apps {
            let (catalog, dir) = demo_catalog()?;
            (catalog, Some(dir))
        } else {
            (AppCatalog::scan(), None)
        };
        // The catalog was read; the temporary desktop files are no longer
        // needed. Removing them keeps a preview from leaving files behind.
        if let Some(dir) = demo_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
        let runtime = session_host::gtk::Runtime {
            settings,
            settings_path: store.path().to_path_buf(),
            catalog,
            screen: args.width.zip(args.height),
            scale: args.scale,
        };
        session_host::gtk::run(runtime).map_err(|e| e.to_string())
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        Err(
            "a live desktop session needs Linux, GTK 4 and a Wayland compositor. \
             Use --headless to draw the surfaces to PNG files on this machine."
                .into(),
        )
    }
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(error) => {
            eprintln!("cobalt-session: {error}");
            eprintln!("try --help");
            return ExitCode::FAILURE;
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cobalt-session: {error}");
            if args.command.is_none() && !args.headless {
                eprintln!("the desktop was not started.");
            }
            ExitCode::FAILURE
        }
    }
}
