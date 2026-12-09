//! The 16 ms frame timer: the one place that touches the session per frame.
//!
//! It drains input and control commands, advances animations, polls the
//! settings file, follows the output scale and size, updates the clock and
//! draws only the surfaces that changed. Everything here is cheap when the
//! desktop is idle: an empty queue and no dirty surface means no drawing.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use gtk4 as gtk;
use gtk4::prelude::*;

use crate::config_watch::ConfigWatcher;
use crate::control::{Command, CommandQueue};
use crate::session::Session;
use system_config::SettingsStore;

use super::input::HostInput;
use super::{output_geometry, GtkHost};

/// True when the environment asks for an event log on stderr.
fn env_flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| {
        let value = value.to_string_lossy();
        !(value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false"))
    })
}

/// One frame timer drives input, animation, settings reload and drawing.
pub(super) fn start(
    application: &gtk::Application,
    cell: &Rc<RefCell<Option<Session<GtkHost>>>>,
    queue: Rc<RefCell<VecDeque<HostInput>>>,
    commands: CommandQueue,
    settings_path: PathBuf,
    follow_output: bool,
) {
    let mut watcher = ConfigWatcher::new(SettingsStore::new(settings_path));
    let cell = cell.clone();
    let application = application.clone();
    let log_input = env_flag("COBALT_LOG_INPUT");
    let log_perf = env_flag("COBALT_LOG_PERF");
    let mut frame: u64 = 0;
    gtk::glib::timeout_add_local(Duration::from_millis(16), move || {
        let mut borrowed = cell.borrow_mut();
        let Some(session) = borrowed.as_mut() else {
            return gtk::glib::ControlFlow::Break;
        };
        let now = super::now_ms();
        let events: Vec<HostInput> = queue.borrow_mut().drain(..).collect();
        for event in events {
            if log_input {
                eprintln!("cobalt-session: input {event:?}");
            }
            let result = match event {
                HostInput::Pointer(event) => session.handle_pointer(event, now),
                HostInput::Key(event) => session.handle_key(event, now),
            };
            match result {
                Ok(outcome) => {
                    if log_input {
                        for action in &outcome.actions {
                            eprintln!("cobalt-session: action {action:?}");
                        }
                    }
                }
                Err(error) => eprintln!("cobalt-session: input error: {error}"),
            }
        }
        let requested: Vec<Command> = commands
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .drain(..)
            .collect();
        let mut quit = false;
        for command in requested {
            match command {
                Command::Toggle => {
                    if let Err(error) = session.toggle_launcher(now) {
                        eprintln!("cobalt-session: cannot toggle the launcher: {error}");
                    }
                }
                Command::Quit => quit = true,
            }
        }
        if quit {
            application.quit();
            return gtk::glib::ControlFlow::Break;
        }
        if let Err(error) = session.tick(now) {
            eprintln!("cobalt-session: {error}");
        }
        // The settings file is polled four times a second: cheap, and a change
        // reaches the desktop while the Appearance window is still open.
        if frame.is_multiple_of(16) {
            if let Some(change) = watcher.poll() {
                match change {
                    Ok(settings) => match session.apply_settings(settings) {
                        Ok(outcome) => eprintln!(
                            "cobalt-session: settings applied, {} surface(s) redrawn",
                            outcome.redraw.len()
                        ),
                        Err(error) => eprintln!("cobalt-session: cannot apply settings: {error}"),
                    },
                    Err(error) => eprintln!("cobalt-session: settings: {error}"),
                }
            }
        }
        // Once a second: follow GTK's dark preference and, when the user did
        // not pin a size, the output's logical size and scale.
        if frame.is_multiple_of(64) {
            if let Some(settings) = gtk::Settings::default() {
                let prefers_dark = settings.is_gtk_application_prefer_dark_theme();
                if let Err(error) = session.set_prefers_dark(prefers_dark) {
                    eprintln!("cobalt-session: cannot follow the colour scheme: {error}");
                }
            }
            if follow_output {
                if let Some((width, height, scale)) = output_geometry() {
                    match session.resize((width, height), scale) {
                        Ok(outcome) if !outcome.redraw.is_empty() => {
                            eprintln!(
                                "cobalt-session: output {width}x{height} at scale {scale} (resized)"
                            );
                        }
                        Ok(_) => {}
                        Err(error) => {
                            eprintln!("cobalt-session: cannot follow the output: {error}");
                        }
                    }
                }
            }
        }
        if frame.is_multiple_of(32) {
            let (clock, date) = system_core::format_utc(
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            );
            session.set_clock(clock, date);
        }
        if log_perf && frame.is_multiple_of(300) {
            let perf = session.perf();
            eprintln!(
                "cobalt-session: perf events={} rendered={} reused={} presents={} \
                 render_us={} last_render_us={} max_render_us={} input_us={} \
                 wallpaper_builds={} wallpaper_reuses={} wallpaper_bytes={}",
                perf.input_events,
                perf.surfaces_rendered,
                perf.surfaces_reused,
                perf.presents,
                perf.render_time_us,
                perf.last_render_us,
                perf.max_render_us,
                perf.input_time_us,
                perf.wallpaper_builds,
                perf.wallpaper_reuses,
                session.wallpaper_bytes()
            );
        }
        if let Err(error) = session.render() {
            eprintln!("cobalt-session: cannot draw the desktop: {error}");
            application.quit();
            return gtk::glib::ControlFlow::Break;
        }
        frame = frame.wrapping_add(1);
        gtk::glib::ControlFlow::Continue
    });
}
