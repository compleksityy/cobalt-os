//! The Cobalt OS session host.
//!
//! The shell crate knows how to draw a panel, a dock and a launcher. This crate
//! knows when to draw them, where they go on a Wayland desktop, and what input
//! means. The parts are separate:
//!
//! - [`input`] turns pointer and key events into targets and clicks.
//! - [`launcher`] is the launcher state machine: open, search, select, activate.
//! - [`apps`] is the catalog of applications that really exist on this machine.
//! - [`render`] draws one surface with the shared design system.
//! - [`host`] is the display boundary. `HeadlessHost` keeps surfaces in memory;
//!   the GTK 4 layer-shell host puts them on a compositor.
//! - [`session`] wires them together and owns the lifecycle.
//! - [`config_watch`] reports settings-file changes so the desktop updates live.
//!
//! Nothing here mentions a compositor by name except the GTK host, so a second
//! backend can be added without touching the session.

pub mod apps;

pub mod config_watch;
#[cfg(unix)]
pub mod control;
#[cfg(target_os = "linux")]
pub mod gtk_host;
pub mod host;
pub mod input;
pub mod launcher;
pub mod render;
pub mod session;

pub use apps::{AppCatalog, CatalogEntry, LaunchError};
pub use config_watch::ConfigWatcher;
pub use host::{HeadlessHost, HostError, SurfaceHost};
pub use input::{
    hit_test, launcher_targets, ClickKind, Key, KeyEvent, Modifiers, NamedKey, Point,
    PointerButton, PointerEvent, PointerTracker, Target,
};
pub use launcher::{LauncherItem, LauncherState};
pub use render::{render_surface, surface_rect, surface_size, Scene, SurfaceImage};
pub use session::{
    Action, LauncherFocus, Outcome, PerfCounters, Session, SessionError, SessionState,
    LAUNCHER_ANIMATION_MS,
};
