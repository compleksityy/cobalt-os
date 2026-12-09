//! Where every Cobalt OS shell surface goes on a Wayland desktop.
//!
//! This crate turns the shell layout into a plan: one layer-shell surface per
//! shell component, with the layer, anchors, margins, exclusive zone and
//! keyboard mode the compositor needs. It also reads the compositor's registry
//! globals and says which required protocols are missing.
//!
//! It is deliberately free of Wayland calls. The GTK4 host in
//! `desktop/session-host` sends the plan to the compositor, and tests check the
//! plan on any platform.

use serde::{Deserialize, Serialize};
use shell::DesktopLayout;
use std::fmt;
use system_config::{Edge, Settings};
use system_ui::Rect;

/// The stacking layer of a layer-shell surface. Lower layers are further back.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    Background,
    Bottom,
    Top,
    Overlay,
}

impl Layer {
    /// The `zwlr_layer_shell_v1` layer index.
    pub fn index(self) -> u32 {
        match self {
            Layer::Background => 0,
            Layer::Bottom => 1,
            Layer::Top => 2,
            Layer::Overlay => 3,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Layer::Background => "background",
            Layer::Bottom => "bottom",
            Layer::Top => "top",
            Layer::Overlay => "overlay",
        }
    }
}

/// How the surface takes keyboard focus.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyboardInteractivity {
    /// Never focused. The surface still gets pointer events.
    #[default]
    None,
    /// Focused when the user clicks it.
    OnDemand,
    /// Always focused, for a modal surface such as the launcher.
    Exclusive,
}

impl KeyboardInteractivity {
    pub fn index(self) -> u32 {
        match self {
            KeyboardInteractivity::None => 0,
            KeyboardInteractivity::OnDemand => 1,
            KeyboardInteractivity::Exclusive => 2,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            KeyboardInteractivity::None => "none",
            KeyboardInteractivity::OnDemand => "on-demand",
            KeyboardInteractivity::Exclusive => "exclusive",
        }
    }
}

/// One surface of the desktop shell.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// The wallpaper. It covers the whole output and takes no input.
    Wallpaper,
    /// A desktop widget card.
    Widget,
    /// A notification card.
    Notification,
    /// The panel, which reserves space at its edge.
    Panel,
    /// The dock.
    Dock,
    /// The launcher, which covers the screen while it is open.
    Launcher,
}

impl Role {
    pub const ALL: [Role; 6] = [
        Role::Wallpaper,
        Role::Widget,
        Role::Notification,
        Role::Panel,
        Role::Dock,
        Role::Launcher,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Role::Wallpaper => "wallpaper",
            Role::Widget => "widget",
            Role::Notification => "notification",
            Role::Panel => "panel",
            Role::Dock => "dock",
            Role::Launcher => "launcher",
        }
    }

    /// The layer-shell namespace. It lets the compositor's rules and window
    /// lists group the surfaces by name.
    pub fn scope(self) -> &'static str {
        match self {
            Role::Wallpaper => "cobalt-wallpaper",
            Role::Widget => "cobalt-widget",
            Role::Notification => "cobalt-notification",
            Role::Panel => "cobalt-panel",
            Role::Dock => "cobalt-dock",
            Role::Launcher => "cobalt-launcher",
        }
    }

    pub fn layer(self) -> Layer {
        match self {
            Role::Wallpaper => Layer::Background,
            Role::Widget => Layer::Bottom,
            Role::Panel | Role::Dock => Layer::Top,
            Role::Notification | Role::Launcher => Layer::Overlay,
        }
    }

    pub fn keyboard(self) -> KeyboardInteractivity {
        match self {
            Role::Launcher => KeyboardInteractivity::Exclusive,
            _ => KeyboardInteractivity::None,
        }
    }

    /// True when the surface covers the whole output.
    pub fn is_fullscreen(self) -> bool {
        matches!(self, Role::Wallpaper | Role::Launcher)
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.id() == id)
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Which screen edges the surface is attached to.
///
/// A surface anchored to opposite edges is stretched on that axis. A surface
/// anchored to one edge keeps its requested size and sits at the margin.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash, Serialize, Deserialize)]
pub struct Anchors {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

impl Anchors {
    pub const NONE: Self = Self {
        top: false,
        bottom: false,
        left: false,
        right: false,
    };
    pub const ALL: Self = Self {
        top: true,
        bottom: true,
        left: true,
        right: true,
    };

    pub fn new(top: bool, bottom: bool, left: bool, right: bool) -> Self {
        Self {
            top,
            bottom,
            left,
            right,
        }
    }

    pub fn count(self) -> usize {
        [self.top, self.bottom, self.left, self.right]
            .into_iter()
            .filter(|a| *a)
            .count()
    }

    pub fn has(self, edge: Edge) -> bool {
        match edge {
            Edge::Top => self.top,
            Edge::Bottom => self.bottom,
            Edge::Left => self.left,
            Edge::Right => self.right,
        }
    }

    /// Stretched along the horizontal axis.
    pub fn stretches_horizontally(self) -> bool {
        self.left && self.right
    }

    /// Stretched along the vertical axis.
    pub fn stretches_vertically(self) -> bool {
        self.top && self.bottom
    }
}

/// Distance from each screen edge, in logical pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Margins {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Margins {
    pub fn get(self, edge: Edge) -> f32 {
        match edge {
            Edge::Top => self.top,
            Edge::Bottom => self.bottom,
            Edge::Left => self.left,
            Edge::Right => self.right,
        }
    }

    pub fn set(&mut self, edge: Edge, value: f32) {
        let value = value.max(0.0);
        match edge {
            Edge::Top => self.top = value,
            Edge::Bottom => self.bottom = value,
            Edge::Left => self.left = value,
            Edge::Right => self.right = value,
        }
    }
}

/// One surface for the session host to create and keep up to date.
#[derive(Clone, PartialEq, Debug)]
pub struct SurfaceSpec {
    pub role: Role,
    pub layer: Layer,
    pub anchors: Anchors,
    pub margins: Margins,
    /// Requested size in logical pixels. 0 means "stretched by the anchors".
    pub width: u32,
    pub height: u32,
    /// Space the compositor keeps free beside this surface, in logical pixels.
    /// `-1` means "take no space and let windows go under".
    pub exclusive_zone: i32,
    pub keyboard: KeyboardInteractivity,
    /// Where the surface sits on the output. Used to draw the matching
    /// wallpaper slice behind the glass.
    pub rect: Rect,
}

impl SurfaceSpec {
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn namespace(&self) -> &'static str {
        self.role.scope()
    }

    /// True when the surface is attached to an edge and reserves space there.
    pub fn reserves_space(&self) -> bool {
        self.exclusive_zone > 0
    }
}

/// Build the surface plan for one output.
///
/// One spec is returned per visible surface. Hidden components are left out, so
/// the host never creates a surface it cannot fill.
pub fn surface_specs(
    layout: &DesktopLayout,
    settings: &Settings,
    screen: (f32, f32),
) -> Vec<SurfaceSpec> {
    let (sw, sh) = (screen.0.max(1.0), screen.1.max(1.0));
    let mut specs = Vec::with_capacity(Role::ALL.len());

    specs.push(SurfaceSpec {
        role: Role::Wallpaper,
        layer: Role::Wallpaper.layer(),
        anchors: Anchors::ALL,
        margins: Margins::default(),
        width: sw.round() as u32,
        height: sh.round() as u32,
        exclusive_zone: 0,
        keyboard: Role::Wallpaper.keyboard(),
        rect: Rect::new(0.0, 0.0, sw, sh),
    });

    if layout.widget.w > 0.0 {
        specs.push(edge_pinned(Role::Widget, layout.widget, screen, None));
    }
    if layout.notification.w > 0.0 {
        specs.push(edge_pinned(
            Role::Notification,
            layout.notification,
            screen,
            None,
        ));
    }

    // The panel reserves its size at the edge unless it is set to auto-hide. An
    // auto-hidden panel must not push windows around.
    let panel_zone = if settings.desktop.panel.autohide {
        0
    } else {
        settings.desktop.panel.size.round() as i32
    };
    specs.push(edge_pinned(
        Role::Panel,
        layout.panel,
        screen,
        Some(panel_zone),
    ));

    if settings.desktop.dock.visible && layout.dock.w > 0.0 {
        specs.push(edge_pinned(Role::Dock, layout.dock, screen, Some(0)));
    }

    specs.push(SurfaceSpec {
        role: Role::Launcher,
        layer: Role::Launcher.layer(),
        anchors: Anchors::ALL,
        margins: Margins::default(),
        width: sw.round() as u32,
        height: sh.round() as u32,
        exclusive_zone: 0,
        keyboard: Role::Launcher.keyboard(),
        rect: Rect::new(0.0, 0.0, sw, sh),
    });

    specs
}

/// A surface anchored to the nearest edges of its rectangle.
fn edge_pinned(
    role: Role,
    rect: Rect,
    screen: (f32, f32),
    exclusive_zone: Option<i32>,
) -> SurfaceSpec {
    let (sw, sh) = screen;
    let mut anchors = Anchors::NONE;
    let mut margins = Margins::default();

    // A panel is a strip along one edge: anchored at both ends of the long axis
    // and at the edge, with the opposite margin equal to its thickness.
    let gap_top = rect.y;
    let gap_bottom = sh - rect.bottom();
    let gap_left = rect.x;
    let gap_right = sw - rect.right();

    if role == Role::Panel {
        // The narrow axis of a panel is its gap to one edge; the long axis spans
        // the screen. The smaller of the two opposing gaps says which side of
        // the screen it hugs.
        let vertical = rect.w < 200.0;
        if vertical {
            anchors.top = true;
            anchors.bottom = true;
            if gap_left <= gap_right {
                anchors.left = true;
                margins.left = gap_left;
            } else {
                anchors.right = true;
                margins.right = gap_right;
            }
        } else {
            anchors.left = true;
            anchors.right = true;
            if gap_top <= gap_bottom {
                anchors.top = true;
                margins.top = gap_top;
            } else {
                anchors.bottom = true;
                margins.bottom = gap_bottom;
            }
        }
        return SurfaceSpec {
            role,
            layer: role.layer(),
            anchors,
            margins,
            width: rect.w.round() as u32,
            height: rect.h.round() as u32,
            exclusive_zone: exclusive_zone.unwrap_or(0),
            keyboard: role.keyboard(),
            rect,
        };
    }

    // Small surfaces keep their exact size and sit at their position. Anchor to
    // the edge each side is closest to: an anchored margin counts from the edge
    // of the usable area, and the panel's exclusive zone moves that edge. A dock
    // pinned to the bottom keeps its 16 px gap whatever the panel does; the same
    // dock pinned to the top would sit 34 px lower than the layout says.
    if gap_top <= gap_bottom {
        anchors.top = true;
        margins.top = gap_top;
    } else {
        anchors.bottom = true;
        margins.bottom = gap_bottom;
    }
    if gap_left <= gap_right {
        anchors.left = true;
        margins.left = gap_left;
    } else {
        anchors.right = true;
        margins.right = gap_right;
    }

    SurfaceSpec {
        role,
        layer: role.layer(),
        anchors,
        margins,
        width: rect.w.round() as u32,
        height: rect.h.round() as u32,
        exclusive_zone: exclusive_zone.unwrap_or(-1),
        keyboard: role.keyboard(),
        rect,
    }
}

/// Protocol names the shell cannot work without.
pub const REQUIRED_GLOBALS: [&str; 2] = ["wl_compositor", "wl_shm"];

/// The layer-shell global. Without it the shell has no desktop surface.
pub const LAYER_SHELL_GLOBAL: &str = "zwlr_layer_shell_v1";

/// Protocol names the shell can use when the compositor offers them.
pub const OPTIONAL_GLOBALS: [&str; 4] = [
    "wp_fractional_scale_manager_v1",
    "zwp_text_input_manager_v3",
    "zxdg_output_manager_v1",
    "xdg_activation_v1",
];

/// A protocol the compositor did not offer, and what stops working without it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Missing {
    pub interface: &'static str,
    pub feature: &'static str,
    pub reason: &'static str,
}

/// The interface names a compositor advertised in `wl_registry`.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Globals {
    names: Vec<String>,
}

impl Globals {
    pub fn new<S: Into<String>>(names: impl IntoIterator<Item = S>) -> Self {
        let mut names: Vec<String> = names.into_iter().map(Into::into).collect();
        names.sort_unstable();
        names.dedup();
        Self { names }
    }

    pub fn has(&self, interface: &str) -> bool {
        self.names.iter().any(|n| n == interface)
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// True when the compositor can host shell surfaces.
    pub fn has_layer_shell(&self) -> bool {
        self.has(LAYER_SHELL_GLOBAL)
    }
}

/// What the shell can and cannot do on the running compositor.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompositorReport {
    pub globals: Globals,
    pub missing: Vec<Missing>,
    pub optional_missing: Vec<Missing>,
}

impl CompositorReport {
    pub fn from_globals(globals: Globals) -> Self {
        let mut missing = Vec::new();
        if !globals.has_layer_shell() {
            missing.push(Missing {
                interface: LAYER_SHELL_GLOBAL,
                feature: "desktop surfaces",
                reason: "the compositor does not implement the wlr-layer-shell protocol, \
                         so the panel, dock and launcher have nowhere to go",
            });
        }
        for name in REQUIRED_GLOBALS {
            if !globals.has(name) {
                missing.push(Missing {
                    interface: name,
                    feature: "software rendering",
                    reason: "the core Wayland interfaces the shell draws with are absent",
                });
            }
        }
        let optional_missing = OPTIONAL_GLOBALS
            .into_iter()
            .filter(|name| !globals.has(name))
            .map(|interface| Missing {
                interface,
                feature: optional_feature(interface),
                reason: optional_reason(interface),
            })
            .collect();
        Self {
            globals,
            missing,
            optional_missing,
        }
    }

    /// An empty report, used when no compositor is connected.
    pub fn unavailable(reason: &'static str) -> Self {
        Self {
            globals: Globals::default(),
            missing: vec![Missing {
                interface: LAYER_SHELL_GLOBAL,
                feature: "desktop surfaces",
                reason,
            }],
            optional_missing: Vec::new(),
        }
    }

    pub fn can_host_shell(&self) -> bool {
        self.missing.is_empty()
    }

    /// One line per missing protocol, for a log or a dialog.
    pub fn notes(&self) -> Vec<String> {
        self.missing
            .iter()
            .map(|m| format!("{}: {}", m.feature, m.reason))
            .collect()
    }

    pub fn layer_shell(&self) -> bool {
        self.globals.has_layer_shell()
    }
}

fn optional_feature(interface: &str) -> &'static str {
    match interface {
        "wp_fractional_scale_manager_v1" => "fractional scaling",
        "zwp_text_input_manager_v3" => "input methods",
        "zxdg_output_manager_v1" => "output names",
        "xdg_activation_v1" => "application focus",
        _ => "optional feature",
    }
}

fn optional_reason(interface: &str) -> &'static str {
    match interface {
        "wp_fractional_scale_manager_v1" => {
            "surfaces snap to whole scale factors, so text can look soft at 125% or 150%"
        }
        "zwp_text_input_manager_v3" => {
            "launcher search accepts only plain keys until an input method is available"
        }
        "zxdg_output_manager_v1" => "monitors are listed by index instead of by name",
        "xdg_activation_v1" => "a launched application may not come to the front",
        _ => "feature not available",
    }
}

/// Why the shell cannot start on this session.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum Unsupported {
    #[error("not a Wayland session: {0}")]
    NotWayland(String),
    #[error("the compositor does not offer wlr-layer-shell: {0}")]
    NoLayerShell(String),
}

/// The environment the session host starts in.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct HostEnvironment {
    pub wayland_display: Option<String>,
    pub session_type: Option<String>,
    pub current_desktop: Option<String>,
    pub display: Option<String>,
}

impl HostEnvironment {
    pub fn detect() -> Self {
        Self::from_vars(|name| std::env::var(name).ok())
    }

    /// The same detection, from a lookup function, so it can be tested.
    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            wayland_display: get("WAYLAND_DISPLAY"),
            session_type: get("XDG_SESSION_TYPE"),
            current_desktop: get("XDG_CURRENT_DESKTOP"),
            display: get("DISPLAY"),
        }
    }

    /// True when the process can talk to a Wayland compositor.
    pub fn has_wayland(&self) -> bool {
        match (&self.wayland_display, &self.session_type) {
            (Some(d), _) if !d.is_empty() => true,
            (_, Some(t)) => t.eq_ignore_ascii_case("wayland"),
            _ => false,
        }
    }

    /// The desktop name the compositor reports, lowercased.
    pub fn desktop(&self) -> Option<String> {
        self.current_desktop
            .as_ref()
            .map(|d| d.to_ascii_lowercase())
    }

    /// Refuse to start, with the reason, when the session cannot host surfaces.
    pub fn check(&self, report: &CompositorReport) -> Result<(), Unsupported> {
        if !self.has_wayland() {
            return Err(Unsupported::NotWayland(
                "WAYLAND_DISPLAY is not set, so there is no compositor to draw on".into(),
            ));
        }
        if !report.can_host_shell() {
            return Err(Unsupported::NoLayerShell(
                report
                    .notes()
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "layer-shell is missing".into()),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell::ShellModel;
    use system_config::LayoutPreset;

    fn model() -> ShellModel {
        ShellModel::with_defaults("21:42".into(), "Mon 8 Dec".into())
    }

    fn plan(settings: &Settings, screen: (f32, f32)) -> Vec<SurfaceSpec> {
        let layout = shell::layout(screen.0, screen.1, settings, &model());
        surface_specs(&layout, settings, screen)
    }

    fn spec(plan: &[SurfaceSpec], role: Role) -> Option<&SurfaceSpec> {
        plan.iter().find(|s| s.role == role)
    }

    #[test]
    fn the_plan_has_one_surface_per_visible_component() {
        let settings = Settings::default();
        let plan = plan(&settings, (1920.0, 1080.0));
        for role in [
            Role::Wallpaper,
            Role::Panel,
            Role::Dock,
            Role::Widget,
            Role::Notification,
            Role::Launcher,
        ] {
            assert!(spec(&plan, role).is_some(), "missing surface {role}");
        }
        assert_eq!(plan.len(), 6);
    }

    #[test]
    fn a_hidden_dock_creates_no_surface() {
        let mut settings = Settings::default();
        settings.desktop.dock.visible = false;
        let plan = plan(&settings, (1920.0, 1080.0));
        assert!(spec(&plan, Role::Dock).is_none());
    }

    #[test]
    fn a_small_screen_drops_the_notification_card() {
        let settings = Settings::default();
        let plan = plan(&settings, (800.0, 600.0));
        assert!(spec(&plan, Role::Notification).is_none());
        assert!(spec(&plan, Role::Panel).is_some());
    }

    #[test]
    fn the_panel_reserves_space_at_its_edge() {
        let settings = Settings::default();
        let plan = plan(&settings, (1920.0, 1080.0));
        let panel = spec(&plan, Role::Panel).expect("panel");
        assert_eq!(panel.exclusive_zone, settings.desktop.panel.size as i32);
        assert!(panel.anchors.stretches_horizontally());
        assert_eq!(panel.layer, Layer::Top);
        assert_eq!(panel.keyboard, KeyboardInteractivity::None);
    }

    #[test]
    fn a_horizontal_panel_anchors_to_its_own_edge() {
        let mut settings = Settings::default();
        for (edge, top, bottom) in [(Edge::Top, true, false), (Edge::Bottom, false, true)] {
            settings.desktop.panel.position = edge;
            let plan = plan(&settings, (1600.0, 900.0));
            let panel = spec(&plan, Role::Panel).expect("panel");
            assert!(
                panel.anchors.left && panel.anchors.right,
                "{edge:?} lost its span"
            );
            assert_eq!((panel.anchors.top, panel.anchors.bottom), (top, bottom));
            if bottom {
                assert_eq!(panel.margins.bottom, 0.0);
            }
            assert_eq!(panel.height, settings.desktop.panel.size as u32);
        }
    }

    #[test]
    fn a_vertical_panel_anchors_to_a_side() {
        let mut settings = Settings::default();
        for (edge, left, right) in [(Edge::Left, true, false), (Edge::Right, false, true)] {
            settings.desktop.panel.position = edge;
            let plan = plan(&settings, (1600.0, 900.0));
            let panel = spec(&plan, Role::Panel).expect("panel");
            assert!(panel.anchors.top && panel.anchors.bottom);
            assert_eq!((panel.anchors.left, panel.anchors.right), (left, right));
            assert_eq!(panel.width, settings.desktop.panel.size as u32);
            assert_eq!(panel.height, 900);
        }
    }

    #[test]
    fn an_auto_hidden_panel_reserves_nothing() {
        let mut settings = Settings::default();
        settings.desktop.panel.autohide = true;
        let plan = plan(&settings, (1600.0, 900.0));
        assert_eq!(spec(&plan, Role::Panel).expect("panel").exclusive_zone, 0);
    }

    #[test]
    fn the_launcher_takes_the_keyboard() {
        let settings = Settings::default();
        let plan = plan(&settings, (1920.0, 1080.0));
        let launcher = spec(&plan, Role::Launcher).expect("launcher");
        assert_eq!(launcher.keyboard, KeyboardInteractivity::Exclusive);
        assert_eq!(launcher.layer, Layer::Overlay);
        assert_eq!(launcher.anchors, Anchors::ALL);
    }

    #[test]
    fn surfaces_sit_where_the_layout_put_them() {
        let settings = Settings::default();
        let screen = (1920.0, 1080.0);
        let layout = shell::layout(screen.0, screen.1, &settings, &model());
        let plan = surface_specs(&layout, &settings, screen);
        let dock = spec(&plan, Role::Dock).expect("dock");
        assert_eq!(dock.rect, layout.dock);
        assert_eq!(dock.width, layout.dock.w.round() as u32);
        assert_eq!(dock.height, layout.dock.h.round() as u32);
        // The dock is placed by margins, so its gaps come straight from the rect.
        assert_eq!(dock.margins.left, layout.dock.x);
        assert_eq!(
            dock.margins.bottom,
            screen.1 - layout.dock.bottom(),
            "a dock near the bottom anchors to the bottom"
        );
        assert!(dock.anchors.bottom);
        assert!(!dock.anchors.top);
    }

    #[test]
    fn every_layout_preset_plans_cleanly() {
        for preset in LayoutPreset::ALL {
            let mut settings = Settings::default();
            settings.apply_layout_preset(preset);
            let plan = plan(&settings, (1366.0, 768.0));
            for s in &plan {
                assert!(s.width > 0 && s.height > 0, "{} has no size", s.role);
                if s.role != Role::Dock && s.role != Role::Widget && s.role != Role::Notification {
                    assert!(s.anchors.count() >= 2, "{} is not anchored", s.role);
                }
            }
        }
    }

    #[test]
    fn layers_follow_the_desktop_stack() {
        assert!(Layer::Background < Layer::Bottom);
        assert!(Layer::Bottom < Layer::Top);
        assert!(Layer::Top < Layer::Overlay);
        assert_eq!(Layer::Overlay.index(), 3);
        assert_eq!(Role::Wallpaper.layer(), Layer::Background);
        assert_eq!(Role::Panel.layer(), Layer::Top);
        assert_eq!(Role::Launcher.layer(), Layer::Overlay);
    }

    #[test]
    fn every_role_has_a_unique_namespace() {
        let mut scopes: Vec<&str> = Role::ALL.iter().map(|r| r.scope()).collect();
        scopes.sort_unstable();
        let count = scopes.len();
        scopes.dedup();
        assert_eq!(scopes.len(), count);
        assert!(scopes.iter().all(|s| s.starts_with("cobalt-")));
    }

    #[test]
    fn a_kwin_like_registry_supports_the_shell() {
        let report = CompositorReport::from_globals(Globals::new([
            "wl_compositor",
            "wl_shm",
            "xdg_wm_base",
            "zwlr_layer_shell_v1",
            "zxdg_output_manager_v1",
            "xdg_activation_v1",
        ]));
        assert!(report.can_host_shell());
        assert!(report.layer_shell());
        assert!(report.notes().is_empty());
        assert_eq!(report.optional_missing.len(), 2);
    }

    #[test]
    fn a_mutter_like_registry_is_refused_with_a_reason() {
        let report = CompositorReport::from_globals(Globals::new([
            "wl_compositor",
            "wl_shm",
            "xdg_wm_base",
            "wp_fractional_scale_manager_v1",
        ]));
        assert!(!report.can_host_shell());
        assert!(!report.layer_shell());
        let notes = report.notes();
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("wlr-layer-shell"));
    }

    #[test]
    fn duplicate_globals_do_not_change_the_report() {
        let a = Globals::new(["wl_compositor", "wl_shm", "wl_shm"]);
        let b = Globals::new(["wl_shm", "wl_compositor"]);
        assert_eq!(a, b);
        assert_eq!(a.len(), 2);
    }

    #[test]
    fn the_environment_check_reports_the_real_cause() {
        let no_wayland = HostEnvironment::from_vars(|_| None);
        assert!(!no_wayland.has_wayland());
        let err = no_wayland
            .check(&CompositorReport::from_globals(Globals::new([
                "wl_compositor",
                "wl_shm",
                "zwlr_layer_shell_v1",
            ])))
            .unwrap_err();
        assert!(matches!(err, Unsupported::NotWayland(_)));

        let wayland = HostEnvironment::from_vars(|name| match name {
            "WAYLAND_DISPLAY" => Some("wayland-0".into()),
            "XDG_CURRENT_DESKTOP" => Some("KDE".into()),
            _ => None,
        });
        assert!(wayland.has_wayland());
        assert_eq!(wayland.desktop().as_deref(), Some("kde"));
        // The session type alone is enough to detect Wayland.
        let typed = HostEnvironment::from_vars(|name| match name {
            "XDG_SESSION_TYPE" => Some("wayland".into()),
            _ => None,
        });
        assert!(typed.has_wayland());
        let err = wayland
            .check(&CompositorReport::from_globals(Globals::new([
                "wl_compositor",
                "wl_shm",
            ])))
            .unwrap_err();
        assert!(matches!(err, Unsupported::NoLayerShell(_)));
    }
}
