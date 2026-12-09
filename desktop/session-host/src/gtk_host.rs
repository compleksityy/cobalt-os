//! The GTK 4 layer-shell host: the live Cobalt OS desktop.
//!
//! One `gtk4::ApplicationWindow` is created per shell component and turned into
//! a layer shell surface with `libgtk4-layer-shell`. The window draws the pixels
//! the portable renderer produced, and its input controllers push events into a
//! queue. A frame timer drains the queue, updates the session and redraws only
//! the surfaces that changed.
//!
//! The queue is what keeps this simple: input callbacks never need a handle on
//! the session, so there is no reference cycle between the windows and the
//! session that owns them.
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
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4_layer_shell::{
    Edge as ShellEdge, KeyboardMode as ShellKeyboard, Layer as ShellLayer, LayerShell,
};

use crate::apps::AppCatalog;
use crate::config_watch::ConfigWatcher;
use crate::control::Command;
use crate::host::{HostError, SurfaceHost};
use crate::input::{Key, KeyEvent, Modifiers, NamedKey, Point, PointerButton, PointerEvent};
use crate::render::SurfaceImage;
use crate::session::Session;
use system_config::{Settings, SettingsStore};
use system_wayland::{
    CompositorReport, Globals, HostEnvironment, KeyboardInteractivity, Layer, Role, SurfaceSpec,
};

/// What the session needs from the command line.
pub struct Runtime {
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub catalog: AppCatalog,
    pub screen: (f32, f32),
    pub scale: f32,
}

/// An event from a GTK controller, in screen coordinates.
#[derive(Clone, Debug)]
enum HostInput {
    Pointer(PointerEvent),
    Key(KeyEvent),
}

/// One surface window and the pixels it shows.
struct Surface {
    window: gtk::ApplicationWindow,
    area: gtk::DrawingArea,
    image: Rc<RefCell<Option<SurfaceImage>>>,
}

/// The GTK host.
pub struct GtkHost {
    application: gtk::Application,
    capabilities: CompositorReport,
    surfaces: BTreeMap<Role, Surface>,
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

/// A cairo surface over the session's premultiplied BGRA pixels.
fn cairo_surface(image: &SurfaceImage) -> Option<gtk::cairo::ImageSurface> {
    let stride = gtk::cairo::Format::ARgb32
        .stride_for_width(image.width)
        .ok()?;
    let mut data = image.bgra.clone();
    data.resize(stride as usize * image.height as usize, 0);
    gtk::cairo::ImageSurface::create_for_data(
        data,
        gtk::cairo::Format::ARgb32,
        image.width as i32,
        image.height as i32,
        stride,
    )
    .ok()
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
        let window = gtk::ApplicationWindow::builder()
            .application(&self.application)
            .title(spec.namespace())
            .build();
        window.set_decorated(false);
        window.set_resizable(false);

        // Sizes are printed once, so a surface that lands in the wrong place can
        // be diagnosed from the session log.
        eprintln!(
            "cobalt-session: {} surface {}x{} at ({}, {}) layer {} keyboard {}",
            spec.role,
            spec.width,
            spec.height,
            spec.rect.x,
            spec.rect.y,
            spec.layer.id(),
            spec.keyboard.id()
        );

        // Turn the window into a layer-shell surface before it is realised.
        window.init_layer_shell();
        window.set_layer(layer(spec.layer));
        window.set_namespace(Some(spec.namespace()));
        window.set_anchor(ShellEdge::Top, spec.anchors.top);
        window.set_anchor(ShellEdge::Bottom, spec.anchors.bottom);
        window.set_anchor(ShellEdge::Left, spec.anchors.left);
        window.set_anchor(ShellEdge::Right, spec.anchors.right);
        window.set_margin(ShellEdge::Top, spec.margins.top.round() as i32);
        window.set_margin(ShellEdge::Right, spec.margins.right.round() as i32);
        window.set_margin(ShellEdge::Bottom, spec.margins.bottom.round() as i32);
        window.set_margin(ShellEdge::Left, spec.margins.left.round() as i32);
        window.set_exclusive_zone(spec.exclusive_zone);
        window.set_keyboard_mode(keyboard(spec.keyboard));

        // A layer surface that is anchored on one edge only takes its size from
        // the window's default size, so it has to be set explicitly.
        window.set_default_size(spec.width as i32, spec.height as i32);
        let area = gtk::DrawingArea::new();
        area.set_content_width(spec.width as i32);
        area.set_content_height(spec.height as i32);
        area.set_size_request(spec.width as i32, spec.height as i32);
        let image: Rc<RefCell<Option<SurfaceImage>>> = Rc::new(RefCell::new(None));
        let for_draw = image.clone();
        area.set_draw_func(move |_, cr, _, _| {
            if let Some(current) = for_draw.borrow().as_ref() {
                if let Some(surface) = cairo_surface(current) {
                    let _ = cr.set_source_surface(&surface, 0.0, 0.0);
                    let _ = cr.paint();
                }
            }
        });
        window.set_child(Some(&area));

        // Pointer input.
        let queue = self.queue.clone();
        let rect = spec.rect;
        let motion = gtk::EventControllerMotion::new();
        let motion_queue = queue.clone();
        motion.connect_motion(move |_, x, y| {
            motion_queue
                .borrow_mut()
                .push_back(HostInput::Pointer(PointerEvent::Move {
                    at: Point::new(rect.x + x as f32, rect.y + y as f32),
                }));
        });
        let leave_queue = queue.clone();
        motion.connect_leave(move |_| {
            leave_queue
                .borrow_mut()
                .push_back(HostInput::Pointer(PointerEvent::Leave));
        });
        window.add_controller(motion);

        let click = gtk::GestureClick::new();
        let press_queue = queue.clone();
        let press_rect = spec.rect;
        click.connect_pressed(move |_, _count, x, y| {
            let at = Point::new(press_rect.x + x as f32, press_rect.y + y as f32);
            let mut queue = press_queue.borrow_mut();
            queue.push_back(HostInput::Pointer(PointerEvent::Press {
                button: PointerButton::Left,
                at,
            }));
            queue.push_back(HostInput::Pointer(PointerEvent::Release {
                button: PointerButton::Left,
                at,
            }));
        });
        window.add_controller(click);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let scroll_queue = queue.clone();
        let scroll_rect = spec.rect;
        scroll.connect_scroll(move |_, _, dy| {
            scroll_queue
                .borrow_mut()
                .push_back(HostInput::Pointer(PointerEvent::Scroll {
                    at: Point::new(scroll_rect.center_x(), scroll_rect.center_y()),
                    delta: -dy as f32,
                }));
            gtk::glib::Propagation::Stop
        });
        window.add_controller(scroll);

        // Keyboard input. Only the launcher takes the keyboard, but adding the
        // controller to every surface keeps focus changes harmless.
        let key_queue = queue.clone();
        let controller = gtk::EventControllerKey::new();
        controller.connect_key_pressed(move |_, keyval, _, state| {
            let modifiers = Modifiers {
                shift: state.contains(gtk::gdk::ModifierType::SHIFT_MASK),
                control: state.contains(gtk::gdk::ModifierType::CONTROL_MASK),
                alt: state.contains(gtk::gdk::ModifierType::ALT_MASK),
                logo: state.contains(gtk::gdk::ModifierType::SUPER_MASK),
            };
            let Some(key) = map_key(keyval) else {
                return gtk::glib::Propagation::Proceed;
            };
            key_queue
                .borrow_mut()
                .push_back(HostInput::Key(KeyEvent { key, modifiers }));
            gtk::glib::Propagation::Stop
        });
        window.add_controller(controller);

        window.present();
        self.surfaces.insert(
            spec.role,
            Surface {
                window,
                area,
                image,
            },
        );
        Ok(())
    }

    fn update(&mut self, spec: &SurfaceSpec, image: &SurfaceImage) -> Result<(), HostError> {
        let Some(surface) = self.surfaces.get_mut(&spec.role) else {
            return Err(HostError::Update {
                role: spec.role,
                reason: "the surface was not created".into(),
            });
        };
        *surface.image.borrow_mut() = Some(image.clone());
        surface.area.queue_draw();
        Ok(())
    }

    fn destroy(&mut self, role: Role) {
        if let Some(surface) = self.surfaces.remove(&role) {
            surface.window.destroy();
        }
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

/// Map a GDK key to a session key.
fn map_key(keyval: gtk::gdk::Key) -> Option<Key> {
    use gtk::gdk::Key as GKey;
    // `gdk::Key` is a newtype with associated constants, not an enum, so the
    // comparison is done with `==` rather than a match.
    let named = if keyval == GKey::Escape {
        Some(NamedKey::Escape)
    } else if keyval == GKey::Return || keyval == GKey::KP_Enter {
        Some(NamedKey::Enter)
    } else if keyval == GKey::Tab {
        Some(NamedKey::Tab)
    } else if keyval == GKey::BackSpace {
        Some(NamedKey::Backspace)
    } else if keyval == GKey::space {
        Some(NamedKey::Space)
    } else if keyval == GKey::Up {
        Some(NamedKey::ArrowUp)
    } else if keyval == GKey::Down {
        Some(NamedKey::ArrowDown)
    } else if keyval == GKey::Left {
        Some(NamedKey::ArrowLeft)
    } else if keyval == GKey::Right {
        Some(NamedKey::ArrowRight)
    } else if keyval == GKey::Home {
        Some(NamedKey::Home)
    } else if keyval == GKey::End {
        Some(NamedKey::End)
    } else if keyval == GKey::Page_Up {
        Some(NamedKey::PageUp)
    } else if keyval == GKey::Page_Down {
        Some(NamedKey::PageDown)
    } else if keyval == GKey::Super_L
        || keyval == GKey::Super_R
        || keyval == GKey::Meta_L
        || keyval == GKey::Meta_R
    {
        Some(NamedKey::Super)
    } else {
        None
    };
    if let Some(named) = named {
        return Some(Key::Named(named));
    }
    keyval.to_unicode().and_then(|c| {
        if c.is_control() {
            None
        } else {
            Some(Key::Char(c))
        }
    })
}

/// Commands that arrive from `cobalt-session --toggle` and `--quit`.
type ControlQueue = Arc<Mutex<VecDeque<Command>>>;

/// Listen for control commands for as long as the session runs.
///
/// The listener lives on its own thread because it only fills a queue; the frame
/// timer applies the commands. A socket left behind by a session that stopped
/// without cleaning up is removed first, so a restart always gets a fresh one.
fn spawn_control_server(commands: ControlQueue) -> Option<PathBuf> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;

    let path = crate::control::socket_path();
    let _ = std::fs::remove_file(&path);
    let listener = match std::os::unix::net::UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!(
                "cobalt-session: cannot listen on {}: {error}",
                path.display()
            );
            return None;
        }
    };
    // Only the logged-in user may drive their own desktop.
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));

    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let mut word = String::new();
            {
                let mut reader = BufReader::new(&stream);
                let _ = reader.read_line(&mut word);
            }
            let answer = match Command::parse(&word) {
                Some(command) => {
                    commands
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .push_back(command);
                    "ok"
                }
                None => "unknown command",
            };
            let _ = (&stream).write_all(format!("{answer}\n").as_bytes());
        }
    });
    Some(path)
}

/// Start the desktop session on the running compositor.
pub fn run(runtime: Runtime) -> Result<(), String> {
    // GTK must be initialised before libgtk4-layer-shell can answer whether the
    // compositor offers the protocol, and before a display connection exists.
    gtk::init().map_err(|error| format!("GTK cannot start: {error}"))?;
    let capabilities = capabilities();
    HostEnvironment::detect()
        .check(&capabilities)
        .map_err(|error| error.to_string())?;

    let application = gtk::Application::builder()
        .application_id("org.cmplx.Session")
        .build();

    let cell: Rc<RefCell<Option<Session<GtkHost>>>> = Rc::new(RefCell::new(None));
    let pending = Rc::new(RefCell::new(Some(runtime)));
    let commands: ControlQueue = Arc::new(Mutex::new(VecDeque::new()));
    let control_socket = spawn_control_server(commands.clone());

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
            let mut session = Session::new(
                host,
                runtime.settings,
                runtime.catalog,
                runtime.screen,
                runtime.scale,
            );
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
            *cell.borrow_mut() = Some(session);
            start_timers(
                application,
                &cell,
                queue,
                commands.clone(),
                runtime.settings_path,
            );
        });
    }

    // The session parses its own arguments (`--settings`, `--width`, ...), so GTK
    // must not parse the process arguments again and reject them.
    application.run_with_args::<&str>(&[]);
    if let Some(path) = control_socket {
        let _ = std::fs::remove_file(path);
    }
    if let Some(mut session) = cell.borrow_mut().take() {
        if let Err(error) = session.shutdown() {
            eprintln!("cobalt-session: shutdown reported {error}");
        }
    }
    Ok(())
}

/// One frame timer drives input, animation, settings reload and drawing.
fn start_timers(
    application: &gtk::Application,
    cell: &Rc<RefCell<Option<Session<GtkHost>>>>,
    queue: Rc<RefCell<VecDeque<HostInput>>>,
    commands: ControlQueue,
    settings_path: PathBuf,
) {
    let mut watcher = ConfigWatcher::new(SettingsStore::new(settings_path));
    let cell = cell.clone();
    let application = application.clone();
    let mut frame: u64 = 0;
    gtk::glib::timeout_add_local(Duration::from_millis(16), move || {
        let mut borrowed = cell.borrow_mut();
        let Some(session) = borrowed.as_mut() else {
            return gtk::glib::ControlFlow::Break;
        };
        let now = now_ms();
        let events: Vec<HostInput> = queue.borrow_mut().drain(..).collect();
        for event in events {
            let result = match event {
                HostInput::Pointer(event) => session.handle_pointer(event, now),
                HostInput::Key(event) => session.handle_key(event, now),
            };
            if let Err(error) = result {
                eprintln!("cobalt-session: input error: {error}");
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
                    Ok(settings) => {
                        if let Err(error) = session.apply_settings(settings) {
                            eprintln!("cobalt-session: cannot apply settings: {error}");
                        }
                    }
                    Err(error) => eprintln!("cobalt-session: settings: {error}"),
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
        if let Err(error) = session.render() {
            eprintln!("cobalt-session: cannot draw the desktop: {error}");
            application.quit();
            return gtk::glib::ControlFlow::Break;
        }
        frame = frame.wrapping_add(1);
        gtk::glib::ControlFlow::Continue
    });
}
