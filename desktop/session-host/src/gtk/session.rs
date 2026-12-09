//! Starting the live session: GTK, the control channel and the application.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gtk4 as gtk;
use gtk4::prelude::*;

use crate::control::ControlServer;
use crate::session::Session;
use system_wayland::HostEnvironment;

use super::{capabilities, frame, output_geometry, GtkHost, Runtime};

/// Start the desktop session on the running compositor.
pub fn run(runtime: Runtime) -> Result<(), String> {
    let process_started = Instant::now();
    // GTK must be initialised before libgtk4-layer-shell can answer whether the
    // compositor offers the protocol, and before a display connection exists.
    gtk::init().map_err(|error| format!("GTK cannot start: {error}"))?;
    let capabilities = capabilities();
    HostEnvironment::detect()
        .check(&capabilities)
        .map_err(|error| error.to_string())?;

    // A real session reads its output instead of assuming 1920 x 1080. An
    // explicit --width, --height or --scale still wins.
    let requested_screen = runtime.screen;
    let detected = output_geometry();
    let screen = requested_screen
        .or_else(|| detected.map(|(width, height, _)| (width, height)))
        .unwrap_or((1920.0, 1080.0));
    let scale = runtime
        .scale
        .or_else(|| detected.map(|(_, _, scale)| scale))
        .unwrap_or(1.0);
    let follow_output = requested_screen.is_none() && runtime.scale.is_none();
    eprintln!(
        "cobalt-session: output {}x{} at scale {} ({})",
        screen.0,
        screen.1,
        scale,
        if follow_output {
            "following the compositor"
        } else {
            "set on the command line"
        }
    );

    let application = gtk::Application::builder()
        .application_id("org.cmplx.Session")
        .build();

    let cell: Rc<RefCell<Option<Session<GtkHost>>>> = Rc::new(RefCell::new(None));
    let pending = Rc::new(RefCell::new(Some(runtime)));
    // A second session cannot own the control socket. GTK forwards its
    // activation to the first one anyway, so this session only loses the
    // channel; the session that is already running keeps it.
    let control = match ControlServer::start() {
        Ok(server) => Some(server),
        Err(error) => {
            eprintln!("cobalt-session: control channel: {error}");
            None
        }
    };
    let commands = control
        .as_ref()
        .map(ControlServer::commands)
        .unwrap_or_default();

    {
        let cell = cell.clone();
        let pending = pending.clone();
        let commands = commands.clone();
        application.connect_activate(move |application| {
            let Some(runtime) = pending.borrow_mut().take() else {
                return;
            };
            let host = GtkHost::new(application, capabilities.clone());
            let queue = host.queue();
            let mut session = Session::new(host, runtime.settings, runtime.catalog, screen, scale);
            // Start in GTK's dark preference instead of flashing dark. This is
            // the GTK setting, not a tested desktop-portal colour scheme.
            if let Some(settings) = gtk::Settings::default() {
                let _ = session.set_prefers_dark(settings.is_gtk_application_prefer_dark_theme());
            }
            if let Err(error) = session.start() {
                eprintln!("cobalt-session: {error}");
                application.quit();
                return;
            }
            if let Err(error) = session.render() {
                eprintln!("cobalt-session: cannot draw the desktop: {error}");
                application.quit();
                return;
            }
            eprintln!(
                "cobalt-session: ready in {} ms",
                process_started.elapsed().as_millis()
            );
            *cell.borrow_mut() = Some(session);
            frame::start(
                application,
                &cell,
                queue,
                commands.clone(),
                runtime.settings_path,
                follow_output,
            );
        });
    }

    // The session parses its own arguments (`--settings`, `--width`, ...), so GTK
    // must not parse the process arguments again and reject them.
    application.run_with_args::<&str>(&[]);
    drop(control);
    if let Some(mut session) = cell.borrow_mut().take() {
        if let Err(error) = session.shutdown() {
            eprintln!("cobalt-session: shutdown reported {error}");
        }
    }
    Ok(())
}
