//! The GTK 4 layer-shell host: the live Cobalt OS desktop.
//!
//! One `gtk4::ApplicationWindow` is created per shell component and turned into
//! a layer shell surface with `libgtk4-layer-shell`. The window shows the pixels
//! the portable renderer produced, and its input controllers push events into a
//! queue. A frame timer drains the queue, updates the session and redraws only
//! the surfaces that changed.
//!
//! The parts are split so that a change stays local:
//!
//! - [`surfaces`] creates, updates and destroys the layer surfaces.
//! - [`input`] converts GTK pointer and key events into session events.
//! - [`render`] turns a surface image into a cairo surface and paints it.
//! - [`frame`] owns the 16 ms timer: input, settings, clock, scale and drawing.
//! - [`session`] starts GTK, the control channel and the application.
//!
//! Requirements: Linux, GTK 4.14 or newer, libgtk4-layer-shell 1.0 or newer and
//! a compositor that implements `zwlr_layer_shell_v1`. KWin, sway, Hyprland,
//! labwc, river, Wayfire and GameScope do. GNOME's Mutter does not, and the
//! session refuses to start on it with a message that says so.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4_layer_shell::{KeyboardMode as ShellKeyboard, Layer as ShellLayer};

use crate::apps::AppCatalog;
use crate::host::{HostError, SurfaceHost};
use crate::render::SurfaceImage;
use system_config::Settings;
use system_wayland::{CompositorReport, Globals, KeyboardInteractivity, Layer, Role, SurfaceSpec};

mod frame;
mod input;
mod render;
mod session;
mod surfaces;

pub use session::run;

use input::HostInput;

/// What the session needs from the command line.
///
/// `screen` and `scale` are `None` when the user did not set them. The live
/// session then reads the compositor's output, which is the only reliable way
/// to know the size of a real monitor.
pub struct Runtime {
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub catalog: AppCatalog,
    pub screen: Option<(f32, f32)>,
    pub scale: Option<f32>,
}

/// The GTK host.
pub struct GtkHost {
    application: gtk::Application,
    capabilities: CompositorReport,
    surfaces: BTreeMap<Role, surfaces::Surface>,
    queue: Rc<RefCell<VecDeque<HostInput>>>,
}

/// What the compositor can do.
///
/// GTK does not expose the Wayland registry, so the host asks
/// libgtk4-layer-shell whether it can initialise a window. When it cannot, the
/// protocol is missing and the session stops with a clear reason.
fn capabilities() -> CompositorReport {
    let mut globals = vec!["wl_compositor", "wl_shm"];
    if gtk4_layer_shell::is_supported() {
        globals.push(system_wayland::LAYER_SHELL_GLOBAL);
    }
    CompositorReport::from_globals(Globals::new(globals))
}

fn layer(layer: Layer) -> ShellLayer {
    match layer {
        Layer::Background => ShellLayer::Background,
        Layer::Bottom => ShellLayer::Bottom,
        Layer::Top => ShellLayer::Top,
        Layer::Overlay => ShellLayer::Overlay,
    }
}

fn keyboard(interactivity: KeyboardInteractivity) -> ShellKeyboard {
    match interactivity {
        KeyboardInteractivity::None => ShellKeyboard::None,
        KeyboardInteractivity::OnDemand => ShellKeyboard::OnDemand,
        KeyboardInteractivity::Exclusive => ShellKeyboard::Exclusive,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The output the shell should fill: logical size and device scale.
///
/// GDK reports the monitor geometry in application (logical) pixels and the
/// scale separately. The scale is fractional on Wayland when the compositor
/// implements `wp_fractional_scale_v1`: 1.25, 1.5 and 1.75 are real values, not
/// rounded to 2. The layer surfaces use logical sizes, and the renderer
/// multiplies them by the scale to get its buffers. Only the first monitor is
/// used; multi-monitor placement is a later stage.
fn output_geometry() -> Option<(f32, f32, f32)> {
    let display = gtk::gdk::Display::default()?;
    let monitors = display.monitors();
    let monitor = monitors.item(0)?.downcast::<gtk::gdk::Monitor>().ok()?;
    let geometry = monitor.geometry();
    if geometry.width() <= 0 || geometry.height() <= 0 {
        return None;
    }
    // Read the property instead of calling `Monitor::scale()`: the gdk4
    // bindings only compile that method with an optional GTK 4.22 feature,
    // while the property exists since GTK 4.12 and the session supports 4.14.
    let fractional = monitor.property::<f64>("scale");
    let scale = if fractional > 0.0 {
        fractional as f32
    } else {
        // GTK older than 4.22 has no fractional monitor scale.
        monitor.scale_factor().max(1) as f32
    };
    Some((geometry.width() as f32, geometry.height() as f32, scale))
}

impl GtkHost {
    fn new(application: &gtk::Application, capabilities: CompositorReport) -> Self {
        Self {
            application: application.clone(),
            capabilities,
            surfaces: BTreeMap::new(),
            queue: Rc::new(RefCell::new(VecDeque::new())),
        }
    }

    fn queue(&self) -> Rc<RefCell<VecDeque<HostInput>>> {
        self.queue.clone()
    }
}

impl SurfaceHost for GtkHost {
    fn capabilities(&self) -> CompositorReport {
        self.capabilities.clone()
    }

    fn create(&mut self, spec: &SurfaceSpec) -> Result<(), HostError> {
        surfaces::create(self, spec)
    }

    fn update(&mut self, spec: &SurfaceSpec, image: &SurfaceImage) -> Result<(), HostError> {
        surfaces::update(self, spec, image)
    }

    fn destroy(&mut self, role: Role) {
        surfaces::destroy(self, role);
    }

    fn present(&mut self) -> Result<(), HostError> {
        // GTK draws on its own frame clock, so there is nothing to flush here.
        Ok(())
    }

    fn destroy_all(&mut self) {
        for (_, surface) in std::mem::take(&mut self.surfaces) {
            surface.window.destroy();
        }
    }
}
