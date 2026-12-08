//! Pointer and keyboard input for the Cobalt OS desktop.
//!
//! The types here carry no toolkit detail: a GTK or Wayland event source
//! converts its own events into these, and the session decides what they mean.
//! That keeps the interaction rules testable without a display.

use shell::{launcher_regions, DesktopLayout, LauncherRegions};
use system_config::Settings;
use system_theme::Theme;
use system_ui::Rect;

/// A point in logical screen coordinates.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn distance_to(self, other: Point) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PointerButton {
    Left,
    Right,
    Middle,
}

/// One pointer event, already in screen coordinates.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PointerEvent {
    Move {
        at: Point,
    },
    Press {
        button: PointerButton,
        at: Point,
    },
    Release {
        button: PointerButton,
        at: Point,
    },
    Scroll {
        at: Point,
        delta: f32,
    },
    /// The pointer left the surface, or the surface lost focus.
    Leave,
}

/// A key with no printable character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NamedKey {
    Escape,
    Enter,
    Tab,
    Backspace,
    Space,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    PageUp,
    PageDown,
    /// The Super key on its own. The session uses it to toggle the launcher.
    Super,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Named(NamedKey),
    Char(char),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    /// Super or Logo.
    pub logo: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyEvent {
    pub key: Key,
    pub modifiers: Modifiers,
}

impl KeyEvent {
    pub fn named(key: NamedKey) -> Self {
        Self {
            key: Key::Named(key),
            modifiers: Modifiers::default(),
        }
    }

    pub fn character(c: char) -> Self {
        Self {
            key: Key::Char(c),
            modifiers: Modifiers::default(),
        }
    }

    pub fn with_modifiers(mut self, modifiers: Modifiers) -> Self {
        self.modifiers = modifiers;
        self
    }

    /// The character this event types, if it types one.
    ///
    /// Control and Alt combinations are shortcuts, not text, so they type
    /// nothing. A space types a space.
    pub fn typed_char(&self) -> Option<char> {
        if self.modifiers.control || self.modifiers.alt || self.modifiers.logo {
            return None;
        }
        match self.key {
            Key::Char(c) if !c.is_control() => Some(c),
            Key::Named(NamedKey::Space) => Some(' '),
            _ => None,
        }
    }
}

/// Something the pointer can point at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Target {
    PanelLauncherButton,
    PanelClock,
    PanelStatus {
        index: usize,
    },
    DockIcon {
        index: usize,
    },
    Widget,
    Notification,
    LauncherSearch,
    LauncherTile {
        index: usize,
    },
    /// The dimmed area around the launcher card.
    LauncherBackdrop,
}

impl Target {
    pub fn id(self) -> String {
        match self {
            Target::PanelLauncherButton => "panel.launcher".into(),
            Target::PanelClock => "panel.clock".into(),
            Target::PanelStatus { index } => format!("panel.status[{index}]"),
            Target::DockIcon { index } => format!("dock.icon[{index}]"),
            Target::Widget => "widget".into(),
            Target::Notification => "notification".into(),
            Target::LauncherSearch => "launcher.search".into(),
            Target::LauncherTile { index } => format!("launcher.tile[{index}]"),
            Target::LauncherBackdrop => "launcher.backdrop".into(),
        }
    }
}

/// What a pointer press meant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClickKind {
    Single,
    Double,
    Right,
    Middle,
}

/// Remembers where the pointer is and when it last pressed, so a second press
/// on the same target counts as a double click.
#[derive(Clone, Debug)]
pub struct PointerTracker {
    hover: Option<Target>,
    pressed: Option<(Target, PointerButton, Point)>,
    last_left_click: Option<(Target, u64, Point)>,
    double_click_ms: u64,
    click_slop: f32,
}

impl Default for PointerTracker {
    fn default() -> Self {
        Self {
            hover: None,
            pressed: None,
            last_left_click: None,
            double_click_ms: 400,
            click_slop: 6.0,
        }
    }
}

impl PointerTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn hover(&self) -> Option<Target> {
        self.hover
    }

    pub fn pressed(&self) -> Option<Target> {
        self.pressed.map(|(t, _, _)| t)
    }

    /// Record the hovered target. Returns true when it changed, so the caller
    /// knows a redraw is needed.
    pub fn set_hover(&mut self, target: Option<Target>) -> bool {
        if self.hover == target {
            return false;
        }
        self.hover = target;
        true
    }

    /// Classify a press. A second left press on the same target within the
    /// double-click window is a double click.
    pub fn press(
        &mut self,
        target: Option<Target>,
        button: PointerButton,
        at: Point,
        now_ms: u64,
    ) -> ClickKind {
        let target = match target {
            Some(t) => t,
            None => {
                self.pressed = None;
                return match button {
                    PointerButton::Left => ClickKind::Single,
                    PointerButton::Right => ClickKind::Right,
                    PointerButton::Middle => ClickKind::Middle,
                };
            }
        };
        self.pressed = Some((target, button, at));
        match button {
            PointerButton::Right => ClickKind::Right,
            PointerButton::Middle => ClickKind::Middle,
            PointerButton::Left => {
                let double = matches!(
                    self.last_left_click,
                    Some((last, when, where_))
                        if last == target
                            && now_ms.saturating_sub(when) <= self.double_click_ms
                            && where_.distance_to(at) <= self.click_slop
                );
                if double {
                    // A third click starts a new pair.
                    self.last_left_click = None;
                    ClickKind::Double
                } else {
                    self.last_left_click = Some((target, now_ms, at));
                    ClickKind::Single
                }
            }
        }
    }

    /// The target of the release, if the press and release match.
    pub fn release(&mut self, at: Point) -> Option<Target> {
        match self.pressed.take() {
            Some((target, _, start)) if start.distance_to(at) <= self.click_slop * 3.0 => {
                Some(target)
            }
            Some((target, _, _)) => Some(target),
            None => None,
        }
    }

    pub fn clear(&mut self) {
        self.hover = None;
        self.pressed = None;
    }
}

/// Find the target under a point.
///
/// The launcher, when open, takes the whole screen: a click inside it is a
/// launcher target and a click outside the card closes it.
pub fn hit_test(
    layout: &DesktopLayout,
    launcher: Option<&LauncherRegions>,
    at: Point,
) -> Option<Target> {
    if let Some(regions) = launcher {
        if regions.search.contains(at.x, at.y) {
            return Some(Target::LauncherSearch);
        }
        for (index, tile) in regions.tiles.iter().enumerate() {
            if tile.contains(at.x, at.y) {
                return Some(Target::LauncherTile { index });
            }
        }
        // The whole screen belongs to the launcher surface while it is open.
        return Some(Target::LauncherBackdrop);
    }

    if layout.panel_launcher_button.contains(at.x, at.y) {
        return Some(Target::PanelLauncherButton);
    }
    if layout.panel_clock.contains(at.x, at.y) {
        return Some(Target::PanelClock);
    }
    for (index, rect) in layout.panel_status.iter().enumerate() {
        if rect.contains(at.x, at.y) {
            return Some(Target::PanelStatus { index });
        }
    }
    for (index, rect) in layout.dock_icons.iter().enumerate() {
        if rect.contains(at.x, at.y) {
            return Some(Target::DockIcon { index });
        }
    }
    if layout.notification.w > 0.0 && layout.notification.contains(at.x, at.y) {
        return Some(Target::Notification);
    }
    if layout.widget.w > 0.0 && layout.widget.contains(at.x, at.y) {
        return Some(Target::Widget);
    }
    None
}

/// The regions of an open launcher, for hit testing.
///
/// `app_count` is the number of entries the launcher is showing, so a click lands
/// on the same tile the painter drew.
pub fn launcher_targets(
    theme: &Theme,
    settings: &Settings,
    app_count: usize,
    layout: &DesktopLayout,
) -> LauncherRegions {
    launcher_regions(theme, settings, app_count, layout)
}

/// True when a rect covers a point. Kept public so hosts can reuse it.
pub fn covers(rect: Rect, at: Point) -> bool {
    rect.contains(at.x, at.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell::{layout, ShellModel};
    use system_config::Settings;

    fn setup() -> (DesktopLayout, Settings, ShellModel) {
        let settings = Settings::default();
        let model = ShellModel::with_defaults("21:42".into(), "Mon 8 Dec".into());
        let layout = layout(1920.0, 1080.0, &settings, &model);
        (layout, settings, model)
    }

    #[test]
    fn the_panel_button_is_hit_and_empty_space_is_not() {
        let (l, _, _) = setup();
        let p = Point::new(
            l.panel_launcher_button.center_x(),
            l.panel_launcher_button.center_y(),
        );
        assert_eq!(hit_test(&l, None, p), Some(Target::PanelLauncherButton));
        assert_eq!(hit_test(&l, None, Point::new(960.0, 900.0)), None);
    }

    #[test]
    fn every_dock_icon_has_its_own_target() {
        let (l, _, _) = setup();
        for (index, rect) in l.dock_icons.iter().enumerate() {
            let p = Point::new(rect.center_x(), rect.center_y());
            assert_eq!(hit_test(&l, None, p), Some(Target::DockIcon { index }));
        }
    }

    #[test]
    fn the_launcher_takes_the_pointer_while_it_is_open() {
        let (l, settings, model) = setup();
        let theme = settings.theme(true);
        let regions = launcher_targets(&theme, &settings, model.apps.len(), &l);
        assert!(!regions.tiles.is_empty());
        let tile = regions.tiles[1];
        assert_eq!(
            hit_test(
                &l,
                Some(&regions),
                Point::new(tile.center_x(), tile.center_y())
            ),
            Some(Target::LauncherTile { index: 1 })
        );
        assert_eq!(
            hit_test(
                &l,
                Some(&regions),
                Point::new(regions.search.center_x(), regions.search.center_y())
            ),
            Some(Target::LauncherSearch)
        );
        // A click on the panel button now belongs to the launcher backdrop.
        let button = Point::new(
            l.panel_launcher_button.center_x(),
            l.panel_launcher_button.center_y(),
        );
        assert_eq!(
            hit_test(&l, Some(&regions), button),
            Some(Target::LauncherBackdrop)
        );
    }

    #[test]
    fn two_quick_presses_are_a_double_click() {
        let mut t = PointerTracker::new();
        let target = Some(Target::DockIcon { index: 0 });
        let at = Point::new(10.0, 10.0);
        assert_eq!(
            t.press(target, PointerButton::Left, at, 1_000),
            ClickKind::Single
        );
        assert_eq!(
            t.press(target, PointerButton::Left, at, 1_150),
            ClickKind::Double
        );
        // The pair is closed, so the next press starts again.
        assert_eq!(
            t.press(target, PointerButton::Left, at, 1_200),
            ClickKind::Single
        );
    }

    #[test]
    fn a_slow_second_press_is_two_single_clicks() {
        let mut t = PointerTracker::new();
        let target = Some(Target::DockIcon { index: 0 });
        let at = Point::new(10.0, 10.0);
        assert_eq!(
            t.press(target, PointerButton::Left, at, 0),
            ClickKind::Single
        );
        assert_eq!(
            t.press(target, PointerButton::Left, at, 5_000),
            ClickKind::Single
        );
    }

    #[test]
    fn a_double_click_on_a_different_target_is_not_a_double_click() {
        let mut t = PointerTracker::new();
        let at = Point::new(10.0, 10.0);
        assert_eq!(
            t.press(
                Some(Target::DockIcon { index: 0 }),
                PointerButton::Left,
                at,
                0
            ),
            ClickKind::Single
        );
        assert_eq!(
            t.press(
                Some(Target::DockIcon { index: 1 }),
                PointerButton::Left,
                at,
                100
            ),
            ClickKind::Single
        );
    }

    #[test]
    fn a_double_click_far_away_is_two_single_clicks() {
        let mut t = PointerTracker::new();
        let target = Some(Target::Widget);
        assert_eq!(
            t.press(target, PointerButton::Left, Point::new(0.0, 0.0), 0),
            ClickKind::Single
        );
        assert_eq!(
            t.press(target, PointerButton::Left, Point::new(80.0, 80.0), 100),
            ClickKind::Single
        );
    }

    #[test]
    fn right_and_middle_presses_keep_their_button() {
        let mut t = PointerTracker::new();
        assert_eq!(
            t.press(
                Some(Target::Widget),
                PointerButton::Right,
                Point::new(1.0, 1.0),
                0
            ),
            ClickKind::Right
        );
        assert_eq!(
            t.press(
                Some(Target::Widget),
                PointerButton::Middle,
                Point::new(1.0, 1.0),
                10
            ),
            ClickKind::Middle
        );
    }

    #[test]
    fn hover_only_reports_a_change_once() {
        let mut t = PointerTracker::new();
        assert!(t.set_hover(Some(Target::Widget)));
        assert!(!t.set_hover(Some(Target::Widget)));
        assert!(t.set_hover(None));
        assert_eq!(t.hover(), None);
    }

    #[test]
    fn a_release_reports_the_target_that_was_pressed() {
        let mut t = PointerTracker::new();
        t.press(
            Some(Target::PanelLauncherButton),
            PointerButton::Left,
            Point::new(20.0, 17.0),
            0,
        );
        assert_eq!(
            t.release(Point::new(21.0, 18.0)),
            Some(Target::PanelLauncherButton)
        );
        assert_eq!(t.release(Point::new(21.0, 18.0)), None);
    }

    #[test]
    fn typing_ignores_shortcut_combinations() {
        assert_eq!(KeyEvent::character('a').typed_char(), Some('a'));
        assert_eq!(KeyEvent::named(NamedKey::Space).typed_char(), Some(' '));
        assert_eq!(KeyEvent::named(NamedKey::Enter).typed_char(), None);
        let ctrl = KeyEvent::character('c').with_modifiers(Modifiers {
            control: true,
            ..Modifiers::default()
        });
        assert_eq!(ctrl.typed_char(), None);
    }
}
