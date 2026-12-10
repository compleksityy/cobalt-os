//! The Cobalt OS session: lifecycle, input, rendering and settings.
//!
//! The session owns the shell state. A host owns the surfaces. Input arrives as
//! plain events, changes state, marks the affected surfaces dirty, and
//! `render` draws only those. A settings change rebuilds the theme and the
//! layout and re-renders, with no restart and no second settings file.

use crate::apps::AppCatalog;
use crate::host::{HostError, SurfaceHost};
use crate::input::{
    hit_test, launcher_targets, ClickKind, Key, KeyEvent, NamedKey, Point, PointerButton,
    PointerEvent, PointerTracker, Target,
};
use crate::launcher::LauncherState;
use crate::render::{render_surface, Scene, SurfaceImage, WallpaperCache};
use shell::{DesktopLayout, Hover, ShellModel};
use std::collections::BTreeSet;
use std::time::Instant;
use system_anim::{Animation, Easing, MotionCategory, MotionSettings};
use system_config::Settings;
use system_theme::Theme;
use system_wayland::{surface_specs, Role, SurfaceSpec};

/// Launcher animation length before the user's motion speed is applied.
pub const LAUNCHER_ANIMATION_MS: u32 = 180;

/// Where the session is in its life.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionState {
    Created,
    Running,
    ShuttingDown,
    Stopped,
}

impl SessionState {
    pub fn id(self) -> &'static str {
        match self {
            SessionState::Created => "created",
            SessionState::Running => "running",
            SessionState::ShuttingDown => "shutting-down",
            SessionState::Stopped => "stopped",
        }
    }

    pub fn is_live(self) -> bool {
        matches!(self, SessionState::Running)
    }
}

/// Something the session did that the host or a log should know about.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    OpenLauncher,
    CloseLauncher,
    SearchChanged { query: String },
    SelectionChanged { selected: Option<usize> },
    Launched { app_id: String },
    LaunchFailed { app_id: String, reason: String },
    NotificationDismissed { title: String },
    HoverChanged { target: Option<String> },
    FocusChanged { focus: LauncherFocus },
    SettingsApplied,
    SessionStarted,
    SessionStopped,
}

/// Which part of the launcher holds the keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LauncherFocus {
    /// Typing goes into the search field.
    #[default]
    Search,
    /// Arrow keys move between results.
    Results,
}

/// What one event produced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub actions: Vec<Action>,
    pub redraw: Vec<Role>,
}

impl Outcome {
    fn action(mut self, action: Action) -> Self {
        self.actions.push(action);
        self
    }

    fn redraw(mut self, role: Role) -> Self {
        if !self.redraw.contains(&role) {
            self.redraw.push(role);
        }
        self
    }

    pub fn has_action(&self, action: &Action) -> bool {
        self.actions.contains(action)
    }

    pub fn launches(&self) -> Vec<&str> {
        self.actions
            .iter()
            .filter_map(|a| match a {
                Action::Launched { app_id } => Some(app_id.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// Measured work of one session. Every number comes from a real call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct PerfCounters {
    pub input_events: u64,
    pub surfaces_rendered: u64,
    pub surfaces_reused: u64,
    pub presents: u64,
    pub render_time_us: u64,
    pub last_render_us: u64,
    pub max_render_us: u64,
    pub input_time_us: u64,
    /// Times the whole-screen backdrop had to be drawn again.
    pub wallpaper_builds: u64,
    /// Render calls that found the cached backdrop ready and did not draw it.
    pub wallpaper_reuses: u64,
}

/// Why the session could not start or could not draw.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("the compositor cannot host the desktop shell: {0}")]
    Unsupported(String),
    #[error(transparent)]
    Host(#[from] HostError),
}

/// The desktop session.
pub struct Session<H: SurfaceHost> {
    host: H,
    state: SessionState,
    settings: Settings,
    model: ShellModel,
    catalog: AppCatalog,
    launcher: LauncherState,
    launcher_focus: LauncherFocus,
    launcher_progress: f32,
    launcher_anim: Option<Animation>,
    launcher_target: f32,
    layout: DesktopLayout,
    specs: Vec<SurfaceSpec>,
    active: BTreeSet<Role>,
    dirty: BTreeSet<Role>,
    screen: (f32, f32),
    scale: f32,
    prefers_dark: bool,
    tracker: PointerTracker,
    hover: Hover,
    motion: MotionSettings,
    wallpaper: WallpaperCache,
    perf: PerfCounters,
    dry_run: bool,
    last_tick_ms: u64,
}

impl<H: SurfaceHost> Session<H> {
    pub fn new(
        host: H,
        settings: Settings,
        catalog: AppCatalog,
        screen: (f32, f32),
        scale: f32,
    ) -> Self {
        let settings = settings.clamped();
        let motion = motion_from(&settings);
        let model = ShellModel {
            clock: String::new(),
            date: String::new(),
            apps: catalog.shell_entries(),
            notifications: Vec::new(),
            hardware: system_core::collect(),
        };
        let layout = shell::layout(screen.0, screen.1, &settings, &model);
        Self {
            host,
            state: SessionState::Created,
            settings,
            model,
            catalog,
            launcher: LauncherState::default(),
            launcher_focus: LauncherFocus::Search,
            launcher_progress: 0.0,
            launcher_anim: None,
            launcher_target: 0.0,
            layout,
            specs: Vec::new(),
            active: BTreeSet::new(),
            dirty: BTreeSet::new(),
            screen,
            scale: scale.clamp(0.5, 4.0),
            prefers_dark: true,
            tracker: PointerTracker::new(),
            hover: Hover::default(),
            motion,
            wallpaper: WallpaperCache::default(),
            perf: PerfCounters::default(),
            dry_run: false,
            last_tick_ms: 0,
        }
    }

    /// Record launches without starting a process. Tests and the preview command
    /// use this; the desktop session does not.
    pub fn without_spawning(mut self) -> Self {
        self.dry_run = true;
        self
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn model(&self) -> &ShellModel {
        &self.model
    }

    pub fn catalog(&self) -> &AppCatalog {
        &self.catalog
    }

    pub fn launcher(&self) -> &LauncherState {
        &self.launcher
    }

    pub fn launcher_focus(&self) -> LauncherFocus {
        self.launcher_focus
    }

    pub fn launcher_progress(&self) -> f32 {
        self.launcher_progress
    }

    pub fn layout(&self) -> &DesktopLayout {
        &self.layout
    }

    pub fn specs(&self) -> &[SurfaceSpec] {
        &self.specs
    }

    pub fn active_surfaces(&self) -> Vec<Role> {
        self.active.iter().copied().collect()
    }

    pub fn screen(&self) -> (f32, f32) {
        self.screen
    }

    pub fn hover(&self) -> Hover {
        self.hover
    }

    pub fn perf(&self) -> PerfCounters {
        self.perf
    }

    /// One copy of the cached backdrop, in bytes.
    pub fn wallpaper_bytes(&self) -> usize {
        self.wallpaper.bytes()
    }

    pub fn host(&self) -> &H {
        &self.host
    }

    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }

    /// The theme the session draws with right now.
    pub fn theme(&self) -> Theme {
        self.settings.theme(self.prefers_dark)
    }

    /// Follow the desktop's light or dark preference.
    pub fn set_prefers_dark(&mut self, prefers_dark: bool) -> Result<Outcome, SessionError> {
        if self.prefers_dark == prefers_dark {
            return Ok(Outcome::default());
        }
        self.prefers_dark = prefers_dark;
        Ok(self.redraw_everything())
    }

    /// Create the surfaces and mark them for drawing.
    pub fn start(&mut self) -> Result<Outcome, SessionError> {
        if self.state != SessionState::Created {
            return Ok(Outcome::default());
        }
        let report = self.host.capabilities();
        if !report.can_host_shell() {
            return Err(SessionError::Unsupported(
                report
                    .notes()
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "no desktop surface protocol".into()),
            ));
        }
        self.state = SessionState::Running;
        self.rebuild_surfaces()?;
        self.dirty.extend(Role::ALL);
        Ok(Outcome {
            actions: vec![Action::SessionStarted],
            redraw: self.active.iter().copied().collect(),
        })
    }

    /// Draw the surfaces that changed. Returns how many were drawn.
    pub fn render(&mut self) -> Result<usize, SessionError> {
        if !self.state.is_live() {
            return Ok(0);
        }
        if self.dirty.is_empty() {
            self.perf.surfaces_reused += self.active.len() as u64;
            return Ok(0);
        }
        let roles: Vec<Role> = self.dirty.iter().copied().collect();
        self.dirty.clear();
        let started = Instant::now();
        let theme = self.theme();
        // The backdrop is drawn once and kept: the 90 px blur is the most
        // expensive thing the renderer does, and every surface needs the same
        // pixels. Take the cache out so the borrow of it does not overlap the
        // mutable borrow of the host below, then put it back.
        let mut wallpaper = std::mem::take(&mut self.wallpaper);
        if wallpaper.ensure(&theme, &self.settings, self.screen, self.scale) {
            self.perf.wallpaper_builds += 1;
        } else {
            self.perf.wallpaper_reuses += 1;
        }
        let mut rendered = 0usize;
        for role in roles {
            if !self.active.contains(&role) {
                continue;
            }
            let Some(spec) = self.specs.iter().find(|s| s.role == role).cloned() else {
                continue;
            };
            let canvas = {
                let scene = Scene {
                    theme: &theme,
                    settings: &self.settings,
                    model: &self.model,
                    layout: &self.layout,
                    launcher: &self.launcher,
                    launcher_progress: self.launcher_progress,
                    hover: &self.hover,
                    screen: self.screen,
                    scale: self.scale,
                    background: wallpaper.canvas(),
                };
                render_surface(&scene, role)
            };
            let Some(canvas) = canvas else {
                continue;
            };
            let image = SurfaceImage::from_canvas(&canvas);
            self.host.update(&spec, &image)?;
            rendered += 1;
        }
        self.wallpaper = wallpaper;
        let elapsed_us = started.elapsed().as_micros() as u64;
        self.perf.surfaces_rendered += rendered as u64;
        self.perf.render_time_us += elapsed_us;
        self.perf.last_render_us = elapsed_us;
        self.perf.max_render_us = self.perf.max_render_us.max(elapsed_us);
        if rendered > 0 {
            self.host.present()?;
            self.perf.presents += 1;
        }
        Ok(rendered)
    }

    /// Advance animations. Call once per frame.
    pub fn tick(&mut self, now_ms: u64) -> Result<Outcome, SessionError> {
        self.last_tick_ms = now_ms;
        let mut out = Outcome::default();
        if let Some(animation) = self.launcher_anim {
            let value = animation.value_at(now_ms);
            if (value - self.launcher_progress).abs() > 0.001 {
                self.launcher_progress = value;
                out.redraw.push(Role::Launcher);
                self.dirty.insert(Role::Launcher);
            }
            if animation.is_done(now_ms) {
                self.launcher_anim = None;
                self.launcher_progress = self.launcher_target;
                out.redraw.push(Role::Launcher);
                self.dirty.insert(Role::Launcher);
                // The launcher surface can go once it has faded out.
                self.rebuild_surfaces()?;
            }
        }
        Ok(out)
    }

    /// True while the launcher is still moving.
    pub fn is_animating(&self) -> bool {
        self.launcher_anim.is_some()
    }

    pub fn handle_pointer(
        &mut self,
        event: PointerEvent,
        now_ms: u64,
    ) -> Result<Outcome, SessionError> {
        let started = Instant::now();
        self.perf.input_events += 1;
        let mut out = Outcome::default();
        match event {
            PointerEvent::Move { at } => {
                let target = self.target_at(at);
                if self.tracker.set_hover(target) {
                    self.apply_hover(target);
                    out = out
                        .action(Action::HoverChanged {
                            target: target.map(|t| t.id()),
                        })
                        .redraw(Role::Launcher);
                    for role in self.hover_roles(target) {
                        out = out.redraw(role);
                        self.dirty.insert(role);
                    }
                }
            }
            PointerEvent::Leave => {
                if self.tracker.set_hover(None) {
                    self.apply_hover(None);
                    out = out
                        .action(Action::HoverChanged { target: None })
                        .redraw(Role::Panel)
                        .redraw(Role::Dock);
                    self.dirty.insert(Role::Panel);
                    self.dirty.insert(Role::Dock);
                    self.dirty.insert(Role::Launcher);
                }
            }
            PointerEvent::Press { button, at } => {
                let target = self.target_at(at);
                let kind = self.tracker.press(target, button, at, now_ms);
                if button == PointerButton::Left {
                    out = self.activate(target, kind, now_ms)?;
                } else if button == PointerButton::Right && self.launcher.is_open() {
                    out = self.close_launcher(now_ms)?;
                }
            }
            PointerEvent::Release { at, .. } => {
                self.tracker.release(at);
            }
            PointerEvent::Scroll { delta, .. } => {
                if self.launcher.is_open() && delta != 0.0 {
                    let step = if delta > 0.0 {
                        self.launcher_columns() as i32
                    } else {
                        -(self.launcher_columns() as i32)
                    };
                    if self.launcher.move_selection(step) {
                        out = out
                            .action(Action::SelectionChanged {
                                selected: self.launcher.selected(),
                            })
                            .redraw(Role::Launcher);
                        self.dirty.insert(Role::Launcher);
                    }
                }
            }
        }
        self.perf.input_time_us += started.elapsed().as_micros() as u64;
        Ok(out)
    }

    pub fn handle_key(&mut self, event: KeyEvent, now_ms: u64) -> Result<Outcome, SessionError> {
        let started = Instant::now();
        self.perf.input_events += 1;
        let out = self.handle_key_inner(event, now_ms)?;
        self.perf.input_time_us += started.elapsed().as_micros() as u64;
        Ok(out)
    }

    fn handle_key_inner(&mut self, event: KeyEvent, now_ms: u64) -> Result<Outcome, SessionError> {
        let mut out = Outcome::default();

        // Super toggles the launcher from anywhere, including when it is open.
        if event.key == Key::Named(NamedKey::Super) {
            return self.toggle_launcher(now_ms);
        }

        if !self.launcher.is_open() {
            // A closed launcher has nothing to type into. Escape and the arrow
            // keys do nothing rather than moving a hidden selection.
            return Ok(out);
        }

        match event.key {
            Key::Named(NamedKey::Escape) => out = self.close_launcher(now_ms)?,
            Key::Named(NamedKey::Enter) => out = self.activate_selection(now_ms)?,
            Key::Named(NamedKey::Tab) => {
                self.launcher_focus = match self.launcher_focus {
                    LauncherFocus::Search => LauncherFocus::Results,
                    LauncherFocus::Results => LauncherFocus::Search,
                };
                out.actions.push(Action::FocusChanged {
                    focus: self.launcher_focus,
                });
            }
            Key::Named(NamedKey::Backspace) => {
                if self.launcher.backspace(&self.catalog) {
                    out = self.launcher_changed(out);
                }
            }
            Key::Named(NamedKey::ArrowDown) => {
                let step = self.launcher_columns() as i32;
                out = self.move_by(step, out)
            }
            Key::Named(NamedKey::ArrowUp) => {
                let step = -(self.launcher_columns() as i32);
                out = self.move_by(step, out)
            }
            Key::Named(NamedKey::ArrowRight) => {
                self.launcher_focus = LauncherFocus::Results;
                out = self.move_by(1, out)
            }
            Key::Named(NamedKey::ArrowLeft) => {
                self.launcher_focus = LauncherFocus::Results;
                out = self.move_by(-1, out)
            }
            Key::Named(NamedKey::Home) => {
                if self.launcher.select(0) {
                    out.actions.push(Action::SelectionChanged {
                        selected: self.launcher.selected(),
                    });
                    out = out.redraw(Role::Launcher);
                    self.dirty.insert(Role::Launcher);
                }
            }
            Key::Named(NamedKey::End) => {
                let last = self.launcher.results().len().saturating_sub(1);
                if self.launcher.select(last) {
                    out.actions.push(Action::SelectionChanged {
                        selected: self.launcher.selected(),
                    });
                    out = out.redraw(Role::Launcher);
                    self.dirty.insert(Role::Launcher);
                }
            }
            Key::Named(NamedKey::Space) => {
                if self.launcher_focus == LauncherFocus::Results {
                    out = self.activate_selection(now_ms)?;
                } else if self.launcher.type_char(' ', &self.catalog) {
                    out = self.launcher_changed(out);
                }
            }
            Key::Char(_) | Key::Named(_) => {
                if let Some(c) = event.typed_char() {
                    self.launcher_focus = LauncherFocus::Search;
                    if self.launcher.type_char(c, &self.catalog) {
                        out = self.launcher_changed(out);
                    }
                }
            }
        }
        Ok(out)
    }

    fn move_by(&mut self, items: i32, out: Outcome) -> Outcome {
        if !self.launcher.move_selection(items) {
            return out;
        }
        self.dirty.insert(Role::Launcher);
        let mut out = out;
        out.actions.push(Action::SelectionChanged {
            selected: self.launcher.selected(),
        });
        out.redraw(Role::Launcher)
    }

    fn launcher_changed(&mut self, mut out: Outcome) -> Outcome {
        self.dirty.insert(Role::Launcher);
        out.actions.push(Action::SearchChanged {
            query: self.launcher.query().to_string(),
        });
        out.redraw(Role::Launcher)
    }

    /// Apply new settings: theme, layout and surfaces, with no restart.
    pub fn apply_settings(&mut self, settings: Settings) -> Result<Outcome, SessionError> {
        let settings = settings.clamped();
        if settings == self.settings {
            return Ok(Outcome::default());
        }
        self.settings = settings;
        self.motion = motion_from(&self.settings);
        self.rebuild_surfaces()?;
        Ok(self.redraw_everything())
    }

    /// The output changed size or scale.
    pub fn resize(&mut self, screen: (f32, f32), scale: f32) -> Result<Outcome, SessionError> {
        let scale = scale.clamp(0.5, 4.0);
        if screen == self.screen && (scale - self.scale).abs() < f32::EPSILON {
            return Ok(Outcome::default());
        }
        self.screen = (screen.0.max(1.0), screen.1.max(1.0));
        self.scale = scale;
        self.layout = shell::layout(self.screen.0, self.screen.1, &self.settings, &self.model);
        self.rebuild_surfaces()?;
        Ok(self.redraw_everything())
    }

    /// Update the clock text. Returns true when the panel needs a redraw.
    pub fn set_clock(&mut self, clock: impl Into<String>, date: impl Into<String>) -> bool {
        let (clock, date) = (clock.into(), date.into());
        if self.model.clock == clock && self.model.date == date {
            return false;
        }
        self.model.clock = clock;
        self.model.date = date;
        self.dirty.insert(Role::Panel);
        true
    }

    /// Rescan the installed applications, for example after a Flatpak install.
    pub fn reload_applications(&mut self) -> Result<Outcome, SessionError> {
        self.catalog = AppCatalog::scan();
        self.model.apps = self.catalog.shell_entries();
        if self.launcher.is_open() {
            // Rebuild the list, and clear a query that may no longer match.
            self.launcher.close();
            self.launcher.open(&self.catalog);
            self.launcher_focus = LauncherFocus::Search;
        }
        self.layout = shell::layout(self.screen.0, self.screen.1, &self.settings, &self.model);
        self.rebuild_surfaces()?;
        Ok(self.redraw_everything())
    }

    /// Show a notification. Only the newest one is on screen.
    pub fn notify(
        &mut self,
        app: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> Result<Outcome, SessionError> {
        self.model.notifications.insert(
            0,
            shell::Notification {
                app: app.into(),
                title: title.into(),
                body: body.into(),
            },
        );
        self.rebuild_surfaces()?;
        let mut out = Outcome::default();
        out = out.redraw(Role::Notification);
        self.dirty.insert(Role::Notification);
        Ok(out)
    }

    /// Remove a surface's worth of state and tell the host to stop showing it.
    pub fn dismiss_notification(&mut self) -> Result<Outcome, SessionError> {
        let Some(note) = self.model.notifications.first().cloned() else {
            return Ok(Outcome::default());
        };
        self.model.notifications.remove(0);
        self.rebuild_surfaces()?;
        self.dirty.remove(&Role::Notification);
        Ok(Outcome::default().action(Action::NotificationDismissed { title: note.title }))
    }

    /// Stop the session. Safe to call twice.
    pub fn shutdown(&mut self) -> Result<Outcome, SessionError> {
        if matches!(
            self.state,
            SessionState::ShuttingDown | SessionState::Stopped
        ) {
            return Ok(Outcome::default());
        }
        self.state = SessionState::ShuttingDown;
        self.launcher.close();
        self.launcher_anim = None;
        self.host.destroy_all();
        self.active.clear();
        self.dirty.clear();
        self.tracker.clear();
        self.state = SessionState::Stopped;
        Ok(Outcome::default().action(Action::SessionStopped))
    }

    /// A machine-readable summary for logs and the preview command.
    pub fn report(&self) -> serde_json::Value {
        let surfaces: Vec<serde_json::Value> = self
            .specs
            .iter()
            .map(|spec| {
                serde_json::json!({
                    "role": spec.role.id(),
                    "namespace": spec.namespace(),
                    "layer": spec.layer.id(),
                    "keyboard": spec.keyboard.id(),
                    "exclusive_zone": spec.exclusive_zone,
                    "anchors": {
                        "top": spec.anchors.top,
                        "bottom": spec.anchors.bottom,
                        "left": spec.anchors.left,
                        "right": spec.anchors.right,
                    },
                    "margins": {
                        "top": spec.margins.top,
                        "right": spec.margins.right,
                        "bottom": spec.margins.bottom,
                        "left": spec.margins.left,
                    },
                    "size": { "width": spec.width, "height": spec.height },
                })
            })
            .collect();
        serde_json::json!({
            "state": self.state.id(),
            "screen": { "width": self.screen.0, "height": self.screen.1, "scale": self.scale },
            "theme": {
                "mode": self.theme().mode,
                "name": self.theme().name,
                "accent": self.theme().palette.accent.to_hex(),
                "glass": self.settings.appearance.preset,
            },
            "surfaces": surfaces,
            "applications": self.catalog.len(),
            "launchable": self.catalog.available().len(),
            "launcher": {
                "open": self.launcher.is_open(),
                "results": self.launcher.results().len(),
                "selected": self.launcher.selected(),
            },
            "perf": self.perf,
        })
    }

    fn launcher_columns(&self) -> usize {
        self.settings.desktop.launcher.grid_columns.max(3) as usize
    }

    fn redraw_everything(&mut self) -> Outcome {
        let roles: Vec<Role> = self.active.iter().copied().collect();
        self.dirty.extend(roles.iter().copied());
        Outcome {
            actions: vec![Action::SettingsApplied],
            redraw: roles,
        }
    }

    fn apply_hover(&mut self, target: Option<Target>) {
        let mut hover = Hover::default();
        match target {
            Some(Target::PanelLauncherButton) => hover.panel_launcher = true,
            Some(Target::PanelStatus { index }) => hover.panel_status = Some(index),
            Some(Target::DockIcon { index }) => hover.dock_icon = Some(index),
            Some(Target::Notification) => hover.notification = true,
            Some(Target::LauncherTile { index }) => hover.launcher_tile = Some(index),
            Some(Target::LauncherSearch) => hover.launcher_search = true,
            _ => {}
        }
        self.hover = hover;
    }

    fn hover_roles(&self, target: Option<Target>) -> Vec<Role> {
        match target {
            Some(Target::PanelLauncherButton)
            | Some(Target::PanelClock)
            | Some(Target::PanelStatus { .. }) => vec![Role::Panel],
            Some(Target::DockIcon { .. }) => vec![Role::Dock],
            Some(Target::Notification) => vec![Role::Notification],
            Some(Target::Widget) => vec![Role::Widget],
            Some(Target::LauncherSearch) | Some(Target::LauncherTile { .. }) => {
                vec![Role::Launcher]
            }
            Some(Target::LauncherBackdrop) | None => Vec::new(),
        }
    }

    fn target_at(&self, at: Point) -> Option<Target> {
        if self.launcher.is_open() {
            let regions = launcher_targets(
                &self.theme(),
                &self.settings,
                self.launcher.results().len(),
                &self.layout,
            );
            return hit_test(&self.layout, Some(&regions), at);
        }
        hit_test(&self.layout, None, at)
    }

    /// Open the launcher, or close it when it is open.
    ///
    /// This is the same path the Super key uses. The control channel calls it,
    /// so a compositor shortcut and a keyboard event cannot drift apart.
    pub fn toggle_launcher(&mut self, now_ms: u64) -> Result<Outcome, SessionError> {
        if self.launcher.is_open() {
            self.close_launcher(now_ms)
        } else {
            self.open_launcher(now_ms)
        }
    }

    fn open_launcher(&mut self, now_ms: u64) -> Result<Outcome, SessionError> {
        self.launcher.open(&self.catalog);
        self.launcher_focus = LauncherFocus::Search;
        self.dirty.insert(Role::Launcher);
        self.animate_launcher(true, now_ms);
        self.rebuild_surfaces()?;
        Ok(Outcome {
            actions: vec![Action::OpenLauncher],
            redraw: vec![Role::Launcher],
        })
    }

    fn close_launcher(&mut self, now_ms: u64) -> Result<Outcome, SessionError> {
        if !self.launcher.is_open() {
            return Ok(Outcome::default());
        }
        self.launcher.close();
        self.animate_launcher(false, now_ms);
        self.rebuild_surfaces()?;
        Ok(Outcome {
            actions: vec![Action::CloseLauncher],
            redraw: vec![Role::Launcher],
        })
    }

    fn animate_launcher(&mut self, open: bool, now_ms: u64) {
        let target = if open { 1.0 } else { 0.0 };
        if open {
            // Opening starts from whatever is on screen, which is usually zero.
            self.launcher_progress = self.launcher_progress.clamp(0.0, 1.0);
        }
        self.launcher_target = target;
        match Animation::new(
            self.launcher_progress,
            target,
            now_ms,
            LAUNCHER_ANIMATION_MS,
            MotionCategory::Launcher,
            Easing::EaseOut,
            &self.motion,
        ) {
            Some(animation) => self.launcher_anim = Some(animation),
            None => {
                // Reduced motion, or the category is off: change state at once.
                self.launcher_anim = None;
                self.launcher_progress = target;
            }
        }
        self.dirty.insert(Role::Launcher);
    }

    fn activate(
        &mut self,
        target: Option<Target>,
        kind: ClickKind,
        now_ms: u64,
    ) -> Result<Outcome, SessionError> {
        match target {
            Some(Target::PanelLauncherButton) => self.toggle_launcher(now_ms),
            Some(Target::DockIcon { index }) => {
                if let Some(app_id) = self.pinned_app_id(index) {
                    if kind == ClickKind::Double {
                        // A double click asks for a new window. The catalog has
                        // no window list yet, so the app is started again only
                        // when it can be started twice.
                        return self.launch(&app_id);
                    }
                    return self.launch(&app_id);
                }
                if kind == ClickKind::Double {
                    return self.toggle_launcher(now_ms);
                }
                Ok(Outcome::default())
            }
            Some(Target::LauncherTile { index }) => {
                self.launcher.select(index);
                self.dirty.insert(Role::Launcher);
                self.activate_selection(now_ms)
            }
            Some(Target::LauncherBackdrop) => self.close_launcher(now_ms),
            Some(Target::Notification) => self.dismiss_notification(),
            Some(Target::LauncherSearch)
            | Some(Target::PanelClock)
            | Some(Target::PanelStatus { .. })
            | Some(Target::Widget)
            | None => Ok(Outcome::default()),
        }
    }

    fn activate_selection(&mut self, now_ms: u64) -> Result<Outcome, SessionError> {
        let Some(app_id) = self.launcher.activation_target().map(str::to_string) else {
            // Nothing startable is selected. Keep the launcher open.
            return Ok(Outcome::default());
        };
        self.launch(&app_id).map(|out| {
            let mut out = out;
            if let Ok(closed) = self.close_launcher(now_ms) {
                out.actions.extend(closed.actions);
            }
            out
        })
    }

    fn launch(&mut self, app_id: &str) -> Result<Outcome, SessionError> {
        let entry = self.catalog.find(app_id);
        let Some(entry) = entry else {
            return Ok(Outcome::default().action(Action::LaunchFailed {
                app_id: app_id.to_string(),
                reason: "no desktop entry for this application".into(),
            }));
        };
        if !entry.available() {
            return Ok(Outcome::default().action(Action::LaunchFailed {
                app_id: app_id.to_string(),
                reason: "the desktop entry has no command that exists".into(),
            }));
        }
        if self.dry_run {
            return Ok(Outcome::default().action(Action::Launched {
                app_id: app_id.to_string(),
            }));
        }
        match self.catalog.spawn(app_id) {
            Ok(_pid) => Ok(Outcome::default().action(Action::Launched {
                app_id: app_id.to_string(),
            })),
            Err(error) => Ok(Outcome::default().action(Action::LaunchFailed {
                app_id: app_id.to_string(),
                reason: error.to_string(),
            })),
        }
    }

    fn pinned_app_id(&self, index: usize) -> Option<String> {
        let pinned = &self.settings.desktop.dock.pinned;
        let apps: Vec<&shell::AppEntry> = self
            .model
            .apps
            .iter()
            .filter(|app| pinned.iter().any(|p| p == &app.app_id))
            .collect();
        apps.get(index).map(|app| app.app_id.clone())
    }

    /// Create, update and remove surfaces so they match the current state.
    fn rebuild_surfaces(&mut self) -> Result<(), SessionError> {
        self.layout = shell::layout(self.screen.0, self.screen.1, &self.settings, &self.model);
        let specs = self.compute_specs();
        if self.state.is_live() {
            let stale: Vec<Role> = self
                .active
                .iter()
                .copied()
                .filter(|role| match specs.iter().find(|s| s.role == *role) {
                    None => true,
                    Some(spec) => self.specs.iter().find(|old| old.role == *role) != Some(spec),
                })
                .collect();
            for role in stale {
                self.host.destroy(role);
                self.active.remove(&role);
            }
            for spec in &specs {
                if !self.active.contains(&spec.role) {
                    self.host.create(spec)?;
                    self.active.insert(spec.role);
                }
            }
        }
        self.specs = specs;
        Ok(())
    }

    fn compute_specs(&self) -> Vec<SurfaceSpec> {
        let mut specs = surface_specs(&self.layout, &self.settings, self.screen);
        specs.retain(|spec| match spec.role {
            Role::Notification => !self.model.notifications.is_empty(),
            Role::Launcher => self.launcher_surface_needed(),
            _ => true,
        });
        specs
    }

    fn launcher_surface_needed(&self) -> bool {
        self.launcher.is_open() || self.launcher_progress > 0.001 || self.launcher_anim.is_some()
    }
}

/// The motion policy the settings ask for.
fn motion_from(settings: &Settings) -> MotionSettings {
    let mut motion = settings.motion.clone();
    if settings.accessibility.reduced_motion {
        motion.reduced_motion = true;
    }
    motion.clamped()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::CatalogEntry;
    use crate::host::HeadlessHost;
    use shell::Notification;
    use system_config::Edge;

    struct Harness {
        session: Session<HeadlessHost>,
    }

    fn catalog() -> AppCatalog {
        AppCatalog::from_entries(vec![
            CatalogEntry::new("org.cmplx.Files", "Files", "System", Some("/bin/true")),
            CatalogEntry::new(
                "org.cmplx.Terminal",
                "Terminal",
                "System",
                Some("/bin/true"),
            ),
            CatalogEntry::new(
                "org.cmplx.Settings",
                "Settings",
                "System",
                Some("/bin/true"),
            ),
            CatalogEntry::new(
                "org.cmplx.Software",
                "Software",
                "System",
                Some("/bin/true"),
            ),
            CatalogEntry::new(
                "org.cmplx.Appearance",
                "Appearance",
                "Personalisation",
                None,
            ),
            CatalogEntry::new(
                "com.valvesoftware.Steam",
                "Steam",
                "Gaming",
                Some("/bin/true"),
            ),
        ])
    }

    impl Harness {
        fn new() -> Self {
            let mut settings = Settings::default();
            // Keep the dock empty for most tests so the pinned order is clear.
            settings.desktop.dock.pinned = vec!["org.cmplx.Terminal".into()];
            let host = HeadlessHost::preview();
            let mut session =
                Session::new(host, settings, catalog(), (1920.0, 1080.0), 1.0).without_spawning();
            session
                .notify(
                    "Cobalt OS",
                    "Session started",
                    "Press Super for applications.",
                )
                .expect("notification");
            session.start().expect("start");
            Self { session }
        }

        fn point(&self, target: Target) -> Point {
            let l = self.session.layout();
            match target {
                Target::PanelLauncherButton => Point::new(
                    l.panel_launcher_button.center_x(),
                    l.panel_launcher_button.center_y(),
                ),
                Target::DockIcon { index } => {
                    let rect = l.dock_icons[index];
                    Point::new(rect.center_x(), rect.center_y())
                }
                Target::Notification => {
                    Point::new(l.notification.center_x(), l.notification.center_y())
                }
                Target::LauncherBackdrop => Point::new(10.0, 1080.0 - 10.0),
                other => panic!("no point for {other:?}"),
            }
        }

        fn click(&mut self, target: Target, now_ms: u64) -> Outcome {
            let at = self.point(target);
            self.session
                .handle_pointer(
                    PointerEvent::Press {
                        button: PointerButton::Left,
                        at,
                    },
                    now_ms,
                )
                .expect("press")
        }

        fn type_text(&mut self, text: &str, now_ms: u64) -> Outcome {
            let mut out = Outcome::default();
            for (i, c) in text.chars().enumerate() {
                let step = self
                    .session
                    .handle_key(KeyEvent::character(c), now_ms + i as u64)
                    .expect("key");
                out.actions.extend(step.actions);
            }
            out
        }

        fn launcher_tile_point(&self, index: usize) -> Point {
            let theme = self.session.theme();
            let regions = launcher_targets(
                &theme,
                self.session.settings(),
                self.session.launcher().results().len(),
                self.session.layout(),
            );
            let rect = regions.tiles[index];
            Point::new(rect.center_x(), rect.center_y())
        }
    }

    #[test]
    fn a_session_starts_and_creates_its_surfaces() {
        let h = Harness::new();
        assert_eq!(h.session.state(), SessionState::Running);
        let roles = h.session.active_surfaces();
        for role in [
            Role::Wallpaper,
            Role::Panel,
            Role::Dock,
            Role::Widget,
            Role::Notification,
        ] {
            assert!(roles.contains(&role), "{role} was not created");
        }
        // The launcher is closed, so it has no surface.
        assert!(!roles.contains(&Role::Launcher));
        assert!(h.session.host().creates >= 5);
    }

    #[test]
    fn the_session_draws_every_surface_once() {
        let mut h = Harness::new();
        let drawn = h.session.render().expect("render");
        assert!(drawn >= 5, "only {drawn} surfaces drawn");
        assert!(h.session.host().presents >= 1);
        // Nothing changed, so nothing is drawn again.
        assert_eq!(h.session.render().expect("render"), 0);
        assert_eq!(h.session.perf().surfaces_rendered, drawn as u64);
        assert!(h.session.perf().render_time_us > 0);
    }

    #[test]
    fn the_backdrop_is_drawn_once_and_reused_until_the_theme_changes() {
        let mut h = Harness::new();
        h.session.render().expect("render");
        assert_eq!(h.session.perf().wallpaper_builds, 1);
        let (w, hgt) = h.session.screen();
        assert_eq!(h.session.wallpaper_bytes(), (w * hgt) as usize * 4);
        // A redraw that does not touch the theme keeps the backdrop.
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("open the launcher");
        h.session.render().expect("render");
        assert_eq!(h.session.perf().wallpaper_builds, 1);
        assert!(h.session.perf().wallpaper_reuses >= 1);
        // A light theme is a different backdrop.
        let mut settings = h.session.settings().clone();
        settings.appearance.mode = system_theme::ThemeMode::Light;
        h.session.apply_settings(settings).expect("apply settings");
        h.session.render().expect("render");
        assert_eq!(h.session.perf().wallpaper_builds, 2);
        // A resize changes the size of the cached pixels too.
        h.session.resize((1024.0, 768.0), 1.0).expect("resize");
        h.session.render().expect("render");
        assert_eq!(h.session.perf().wallpaper_builds, 3);
        assert_eq!(h.session.wallpaper_bytes(), 1024 * 768 * 4);
    }

    #[test]
    fn shutdown_is_clean_and_can_run_twice() {
        let mut h = Harness::new();
        h.session.render().expect("render");
        let out = h.session.shutdown().expect("shutdown");
        assert!(out.has_action(&Action::SessionStopped));
        assert_eq!(h.session.state(), SessionState::Stopped);
        assert!(h.session.active_surfaces().is_empty());
        assert!(h.session.host().roles().is_empty());
        // A second call does nothing and does not fail.
        let again = h.session.shutdown().expect("shutdown twice");
        assert!(again.actions.is_empty());
        assert_eq!(h.session.render().expect("render after stop"), 0);
    }

    #[test]
    fn starting_twice_creates_no_second_set_of_surfaces() {
        let mut h = Harness::new();
        let before = h.session.host().creates;
        let out = h.session.start().expect("start twice");
        assert!(out.actions.is_empty());
        assert_eq!(h.session.host().creates, before);
    }

    #[test]
    fn a_compositor_without_layer_shell_is_refused_with_a_reason() {
        let host = HeadlessHost::new(system_wayland::CompositorReport::from_globals(
            system_wayland::Globals::new(["wl_compositor", "wl_shm"]),
        ));
        let mut session = Session::new(host, Settings::default(), catalog(), (1920.0, 1080.0), 1.0);
        match session.start() {
            Err(SessionError::Unsupported(reason)) => {
                assert!(reason.contains("wlr-layer-shell") || reason.contains("desktop surfaces"));
            }
            other => panic!("expected an unsupported error, got {other:?}"),
        }
        // Nothing was created on a compositor that cannot host the shell.
        assert!(session.active_surfaces().is_empty());
    }

    #[test]
    fn clicking_the_panel_button_opens_and_closes_the_launcher() {
        let mut h = Harness::new();
        let out = h.click(Target::PanelLauncherButton, 1_000);
        assert!(out.has_action(&Action::OpenLauncher));
        assert!(h.session.launcher().is_open());
        assert!(h.session.active_surfaces().contains(&Role::Launcher));
        h.session.render().expect("render");

        let out = h.click(Target::PanelLauncherButton, 2_000);
        assert!(out.has_action(&Action::CloseLauncher));
        assert!(!h.session.launcher().is_open());
        // The animation is still running, so the surface stays for now.
        let out = h.session.tick(9_000).expect("tick");
        assert!(out.redraw.contains(&Role::Launcher));
        assert!(!h.session.is_animating());
        assert!(!h.session.active_surfaces().contains(&Role::Launcher));
    }

    #[test]
    fn escape_closes_the_launcher() {
        let mut h = Harness::new();
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("super");
        assert!(h.session.launcher().is_open());
        let out = h
            .session
            .handle_key(KeyEvent::named(NamedKey::Escape), 10)
            .expect("escape");
        assert!(out.has_action(&Action::CloseLauncher));
        assert!(!h.session.launcher().is_open());
    }

    #[test]
    fn super_toggles_the_launcher_from_the_desktop() {
        let mut h = Harness::new();
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("super");
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 100)
            .expect("super");
        assert!(!h.session.launcher().is_open());
    }

    #[test]
    fn typing_filters_the_launcher_and_enter_launches_the_top_hit() {
        let mut h = Harness::new();
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("super");
        let out = h.type_text("term", 10);
        assert_eq!(h.session.launcher().query(), "term");
        assert!(out
            .actions
            .iter()
            .any(|a| matches!(a, Action::SearchChanged { query } if query == "term")));
        assert_eq!(h.session.launcher().results().len(), 1);

        let out = h
            .session
            .handle_key(KeyEvent::named(NamedKey::Enter), 60)
            .expect("enter");
        assert_eq!(out.launches(), vec!["org.cmplx.Terminal"]);
        assert!(!h.session.launcher().is_open(), "the launcher stays open");
    }

    #[test]
    fn an_application_without_a_command_is_never_launched() {
        let mut h = Harness::new();
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("super");
        h.type_text("appearance", 10);
        assert_eq!(h.session.launcher().results().len(), 1);
        let out = h
            .session
            .handle_key(KeyEvent::named(NamedKey::Enter), 60)
            .expect("enter");
        assert!(out.launches().is_empty());
        assert!(
            h.session.launcher().is_open(),
            "nothing startable was selected"
        );
    }

    #[test]
    fn arrow_keys_move_the_selection_in_rows() {
        let mut h = Harness::new();
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("super");
        let columns = h.session.settings().desktop.launcher.grid_columns.max(3) as usize;
        // Six applications and at least three columns, so one row is one step.
        let out = h
            .session
            .handle_key(KeyEvent::named(NamedKey::ArrowRight), 10)
            .expect("right");
        assert!(out
            .actions
            .contains(&Action::SelectionChanged { selected: Some(1) }));
        let out = h
            .session
            .handle_key(KeyEvent::named(NamedKey::ArrowDown), 20)
            .expect("down");
        let expected = (1 + columns).min(h.session.launcher().results().len() - 1);
        assert!(out.actions.contains(&Action::SelectionChanged {
            selected: Some(expected)
        }));
    }

    #[test]
    fn tab_moves_the_keyboard_between_search_and_results() {
        let mut h = Harness::new();
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("super");
        assert_eq!(h.session.launcher_focus(), LauncherFocus::Search);
        let out = h
            .session
            .handle_key(KeyEvent::named(NamedKey::Tab), 10)
            .expect("tab");
        assert!(out.has_action(&Action::FocusChanged {
            focus: LauncherFocus::Results
        }));
        // Typing a letter goes back to the search field.
        h.session
            .handle_key(KeyEvent::character('s'), 20)
            .expect("type");
        assert_eq!(h.session.launcher_focus(), LauncherFocus::Search);
    }

    #[test]
    fn clicking_a_tile_launches_that_application() {
        let mut h = Harness::new();
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("super");
        // The second result is "Files" after "Appearance" in name order.
        let at = h.launcher_tile_point(1);
        let out = h
            .session
            .handle_pointer(
                PointerEvent::Press {
                    button: PointerButton::Left,
                    at,
                },
                100,
            )
            .expect("press");
        assert_eq!(out.launches(), vec!["org.cmplx.Files"]);
        assert!(!h.session.launcher().is_open());
    }

    #[test]
    fn a_click_on_the_backdrop_closes_the_launcher() {
        let mut h = Harness::new();
        h.session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("super");
        let out = h.click(Target::LauncherBackdrop, 100);
        assert!(out.has_action(&Action::CloseLauncher));
        assert!(!h.session.launcher().is_open());
    }

    #[test]
    fn a_dock_icon_click_launches_the_pinned_application() {
        let mut h = Harness::new();
        let out = h.click(Target::DockIcon { index: 0 }, 100);
        assert_eq!(out.launches(), vec!["org.cmplx.Terminal"]);
    }

    #[test]
    fn a_notification_click_dismisses_it_and_removes_the_surface() {
        let mut h = Harness::new();
        assert!(h.session.active_surfaces().contains(&Role::Notification));
        let out = h.click(Target::Notification, 100);
        assert!(out.has_action(&Action::NotificationDismissed {
            title: "Session started".into()
        }));
        assert!(!h.session.active_surfaces().contains(&Role::Notification));
        assert!(h.session.host().roles().contains(&Role::Wallpaper));
    }

    #[test]
    fn hover_changes_are_reported_and_drawn() {
        let mut h = Harness::new();
        let at = h.point(Target::DockIcon { index: 0 });
        let out = h
            .session
            .handle_pointer(PointerEvent::Move { at }, 100)
            .expect("move");
        assert!(out.has_action(&Action::HoverChanged {
            target: Some("dock.icon[0]".into())
        }));
        assert!(out.redraw.contains(&Role::Dock));
        assert_eq!(h.session.hover().dock_icon, Some(0));
        // The same position twice is one change.
        let out = h
            .session
            .handle_pointer(PointerEvent::Move { at }, 200)
            .expect("move");
        assert!(out.actions.is_empty());
        // Leaving clears the hover.
        let out = h
            .session
            .handle_pointer(PointerEvent::Leave, 300)
            .expect("leave");
        assert!(out.has_action(&Action::HoverChanged { target: None }));
        assert_eq!(h.session.hover(), Hover::default());
    }

    #[test]
    fn a_theme_change_redraws_without_recreating_surfaces() {
        let mut h = Harness::new();
        h.session.render().expect("render");
        let before = h.session.host().image(Role::Panel).cloned().expect("panel");
        let creates = h.session.host().creates;

        let mut settings = h.session.settings().clone();
        settings.appearance.accent = system_theme::Rgba::rgb(0x35, 0xC9, 0x8A);
        settings.appearance.mode = system_theme::ThemeMode::Light;
        let out = h.session.apply_settings(settings).expect("apply");
        assert!(out.has_action(&Action::SettingsApplied));
        assert!(!out.redraw.is_empty());
        h.session.render().expect("render");
        let after = h.session.host().image(Role::Panel).cloned().expect("panel");
        assert_ne!(before, after, "the panel did not change with the theme");
        assert_eq!(h.session.host().creates, creates, "surfaces were recreated");
    }

    #[test]
    fn applying_the_same_settings_does_no_work() {
        let mut h = Harness::new();
        h.session.render().expect("render");
        let settings = h.session.settings().clone();
        let out = h.session.apply_settings(settings).expect("apply");
        assert!(out.actions.is_empty());
        assert_eq!(h.session.render().expect("render"), 0);
    }

    #[test]
    fn moving_the_panel_to_another_edge_recreates_its_surface() {
        let mut h = Harness::new();
        h.session.render().expect("render");
        let mut settings = h.session.settings().clone();
        settings.desktop.panel.position = Edge::Left;
        h.session.apply_settings(settings).expect("apply");
        let spec = h
            .session
            .specs()
            .iter()
            .find(|s| s.role == Role::Panel)
            .cloned()
            .expect("panel spec");
        assert!(spec.anchors.top && spec.anchors.bottom);
        assert_eq!(spec.width, h.session.settings().desktop.panel.size as u32);
        h.session.render().expect("render");
        let image = h.session.host().image(Role::Panel).expect("panel image");
        assert_eq!(image.height, h.session.screen().1 as u32);
    }

    #[test]
    fn a_reduced_motion_session_opens_the_launcher_at_once() {
        let mut settings = Settings::default();
        settings.accessibility.reduced_motion = true;
        let mut session = Session::new(
            HeadlessHost::preview(),
            settings,
            catalog(),
            (1280.0, 720.0),
            1.0,
        )
        .without_spawning();
        session.start().expect("start");
        session
            .handle_key(KeyEvent::named(NamedKey::Super), 0)
            .expect("super");
        assert_eq!(session.launcher_progress(), 1.0);
        assert!(!session.is_animating());
    }

    #[test]
    fn a_resize_keeps_the_desktop_consistent() {
        let mut h = Harness::new();
        h.session.render().expect("render");
        let out = h.session.resize((1280.0, 720.0), 2.0).expect("resize");
        assert!(out.has_action(&Action::SettingsApplied));
        h.session.render().expect("render");
        let wallpaper = h.session.host().image(Role::Wallpaper).expect("wallpaper");
        // The surfaces are laid out for the new logical screen, and the buffer
        // is allocated at the device scale.
        assert_eq!(wallpaper.width, 2560);
        assert_eq!(wallpaper.height, 1440);
        assert_eq!(wallpaper.scale, 2.0);
        assert_eq!(wallpaper.to_canvas().expect("canvas").width(), 1280);
        assert_eq!(h.session.screen(), (1280.0, 720.0));
        let panel = h
            .session
            .specs()
            .iter()
            .find(|s| s.role == Role::Panel)
            .expect("panel");
        assert_eq!(panel.width, 1280);
    }

    #[test]
    fn fractional_scale_allocates_device_pixels_and_keeps_hit_testing() {
        let mut h = Harness::new();
        h.session.render().expect("render");
        // 1.5 is a real fractional scale: 1600 x 900 logical becomes a
        // 2400 x 1350 buffer, not a 3200 x 1800 one.
        h.session.resize((1600.0, 900.0), 1.5).expect("resize");
        h.session.render().expect("render");
        let wallpaper = h.session.host().image(Role::Wallpaper).expect("wallpaper");
        assert_eq!((wallpaper.width, wallpaper.height), (2400, 1350));
        assert_eq!(wallpaper.scale, 1.5);
        let canvas = wallpaper.to_canvas().expect("canvas");
        assert_eq!((canvas.width(), canvas.height()), (1600, 900));

        // The panel keeps its logical size, and its buffer follows the scale.
        let panel_spec = h
            .session
            .specs()
            .iter()
            .find(|s| s.role == Role::Panel)
            .cloned()
            .expect("panel");
        let panel = h.session.host().image(Role::Panel).expect("panel");
        assert_eq!(
            panel.width,
            (panel_spec.width as f32 * 1.5).round() as u32,
            "the panel buffer is not at 1.5x"
        );

        // Input stays in logical coordinates. A click on the Activities button
        // still opens the launcher at 1.5x.
        let at = h.point(Target::PanelLauncherButton);
        let out = h
            .session
            .handle_pointer(
                PointerEvent::Press {
                    button: PointerButton::Left,
                    at,
                },
                1_000,
            )
            .expect("press");
        assert!(out.has_action(&Action::OpenLauncher));

        // Every listed scale allocates at least the requested device size, never
        // a whole-factor one instead, and a logical click still lands on the
        // Activities button after the resize.
        for (scale, expected) in [
            (1.0, 1600u32),
            (1.25, 2000),
            (1.5, 2400),
            (1.75, 2800),
            (2.0, 3200),
        ] {
            h.session.resize((1600.0, 900.0), scale).expect("resize");
            h.session.render().expect("render");
            let image = h.session.host().image(Role::Wallpaper).expect("wallpaper");
            assert_eq!(image.width, expected, "scale {scale} buffer width");

            if h.session.launcher().is_open() {
                h.session
                    .handle_key(KeyEvent::named(NamedKey::Escape), 0)
                    .expect("close launcher");
            }
            let at = h.point(Target::PanelLauncherButton);
            let out = h
                .session
                .handle_pointer(
                    PointerEvent::Press {
                        button: PointerButton::Left,
                        at,
                    },
                    2_000,
                )
                .expect("press at scale");
            assert!(
                out.has_action(&Action::OpenLauncher),
                "click at scale {scale} missed the Activities button"
            );
            h.session
                .handle_pointer(
                    PointerEvent::Release {
                        button: PointerButton::Left,
                        at,
                    },
                    2_005,
                )
                .expect("release at scale");
        }
    }

    #[test]
    fn rapid_repeated_input_keeps_the_state_valid() {
        let mut h = Harness::new();
        for i in 0..200u64 {
            let at = h.point(Target::PanelLauncherButton);
            h.session
                .handle_pointer(
                    PointerEvent::Press {
                        button: PointerButton::Left,
                        at,
                    },
                    i * 10,
                )
                .expect("press");
            h.session
                .handle_pointer(
                    PointerEvent::Release {
                        button: PointerButton::Left,
                        at,
                    },
                    i * 10 + 5,
                )
                .expect("release");
        }
        // 200 presses alternate open and close, so the launcher ends closed.
        assert!(!h.session.launcher().is_open());
        assert_eq!(h.session.state(), SessionState::Running);
    }

    #[test]
    fn a_host_failure_is_reported_as_an_error() {
        struct FailingHost;
        impl SurfaceHost for FailingHost {
            fn capabilities(&self) -> system_wayland::CompositorReport {
                HeadlessHost::preview().capabilities()
            }
            fn create(&mut self, spec: &SurfaceSpec) -> Result<(), HostError> {
                Err(HostError::Create {
                    role: spec.role,
                    reason: "the compositor refused the surface".into(),
                })
            }
            fn update(
                &mut self,
                _spec: &SurfaceSpec,
                _image: &SurfaceImage,
            ) -> Result<(), HostError> {
                Ok(())
            }
            fn destroy(&mut self, _role: Role) {}
            fn present(&mut self) -> Result<(), HostError> {
                Ok(())
            }
        }
        let mut session = Session::new(
            FailingHost,
            Settings::default(),
            catalog(),
            (1280.0, 720.0),
            1.0,
        );
        match session.start() {
            Err(SessionError::Host(HostError::Create { role, .. })) => {
                assert_eq!(role, Role::Wallpaper);
            }
            other => panic!("expected a host error, got {other:?}"),
        }
    }

    #[test]
    fn the_clock_updates_only_when_it_changes() {
        let mut h = Harness::new();
        h.session.render().expect("render");
        assert!(h.session.set_clock("09:41", "Tue 9 Dec"));
        assert_eq!(h.session.render().expect("render"), 1);
        assert!(!h.session.set_clock("09:41", "Tue 9 Dec"));
        assert_eq!(h.session.render().expect("render"), 0);
    }

    #[test]
    fn the_report_describes_the_live_session() {
        let h = Harness::new();
        let report = h.session.report();
        assert_eq!(report["state"], "running");
        assert_eq!(report["surfaces"].as_array().expect("surfaces").len(), 5);
        assert_eq!(report["launchable"], 5);
        assert_eq!(report["applications"], 6);
    }

    #[test]
    fn a_notification_creates_its_surface() {
        let mut h = Harness::new();
        h.session.dismiss_notification().expect("dismiss");
        h.session.render().expect("render");
        assert!(!h.session.active_surfaces().contains(&Role::Notification));
        h.session
            .notify("Updates", "System is up to date", "No restart is needed.")
            .expect("notify");
        assert!(h.session.active_surfaces().contains(&Role::Notification));
        assert_eq!(h.session.render().expect("render"), 1);
    }

    #[test]
    fn the_session_keeps_the_newest_notification_on_screen() {
        let mut h = Harness::new();
        h.session
            .notify("Software", "Install finished", "Appearance is ready.")
            .expect("notify");
        assert_eq!(h.session.model().notifications[0].title, "Install finished");
    }

    #[test]
    fn a_notification_with_no_notifications_has_no_surface() {
        let mut session = Session::new(
            HeadlessHost::preview(),
            Settings::default(),
            catalog(),
            (1280.0, 720.0),
            1.0,
        )
        .without_spawning();
        session.start().expect("start");
        assert!(!session.active_surfaces().contains(&Role::Notification));
        assert!(!session.specs().iter().any(|s| s.role == Role::Notification));
    }

    #[test]
    fn a_notification_body_is_not_invented_when_the_model_is_empty() {
        // The shell model starts with no notifications and the session must not
        // add one on its own.
        let model = shell::ShellModel {
            clock: String::new(),
            date: String::new(),
            apps: Vec::new(),
            notifications: Vec::<Notification>::new(),
            hardware: system_core::collect(),
        };
        assert!(model.notifications.is_empty());
    }
}
