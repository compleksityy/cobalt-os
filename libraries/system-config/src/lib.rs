//! Validated and persistent user settings.
//!
//! The settings file is the single source of truth for the desktop and for
//! every application. Writers go through [`Settings::clamped`], so a bad value
//! from a hand edit or an older release can never reach a renderer.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use system_anim::MotionSettings;
use system_theme::{GlassParams, GlassPreset, Rgba, Theme, ThemeMode, Typography};

/// Bumped when a migration is needed.
///
/// 2 adds the `motion` section. An older file still loads, because every
/// section has a default.
pub const SCHEMA_VERSION: u32 = 2;

/// Errors from loading or saving settings.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error("settings syntax is not valid TOML: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("settings cannot be serialised: {0}")]
    Serialise(#[from] toml::ser::Error),
}

/// An edge of the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];

    pub fn id(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }

    /// True when the edge runs horizontally.
    pub fn is_horizontal(self) -> bool {
        matches!(self, Edge::Top | Edge::Bottom)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LauncherLayout {
    #[default]
    Grid,
    List,
    Compact,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelSettings {
    pub position: Edge,
    pub size: f32,
    pub autohide: bool,
    pub blur: bool,
    pub show_clock: bool,
    pub show_status: bool,
    pub show_tray: bool,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            position: Edge::Top,
            size: 34.0,
            autohide: false,
            blur: true,
            show_clock: true,
            show_status: true,
            show_tray: true,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DockSettings {
    pub visible: bool,
    pub position: Edge,
    pub size: f32,
    pub icon_size: f32,
    pub spacing: f32,
    pub autohide: bool,
    pub pinned: Vec<String>,
}

impl Default for DockSettings {
    fn default() -> Self {
        Self {
            visible: true,
            position: Edge::Bottom,
            size: 68.0,
            icon_size: 44.0,
            spacing: 10.0,
            autohide: false,
            pinned: vec![
                "org.cmplx.Files".into(),
                "org.cmplx.Terminal".into(),
                "com.valvesoftware.Steam".into(),
                "org.cmplx.Gaming".into(),
                "org.cmplx.Software".into(),
                "org.cmplx.Settings".into(),
            ],
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherSettings {
    pub layout: LauncherLayout,
    pub show_categories: bool,
    pub show_recent: bool,
    pub grid_columns: u8,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            layout: LauncherLayout::Grid,
            show_categories: true,
            show_recent: true,
            grid_columns: 6,
        }
    }
}

/// A desktop widget and where it sits, in fractions of the screen.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct WidgetSettings {
    pub kind: String,
    /// 0.0..=1.0 from the left.
    pub x: f32,
    /// 0.0..=1.0 from the top.
    pub y: f32,
    pub scale: f32,
    pub enabled: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopSettings {
    pub panel: PanelSettings,
    pub dock: DockSettings,
    pub launcher: LauncherSettings,
    pub widgets: Vec<WidgetSettings>,
}

/// Wallpaper configuration.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperSettings {
    /// Absolute path, or a name of a bundled wallpaper.
    pub path: String,
    /// `fill`, `fit`, `stretch`, `center` or `tile`.
    pub mode: String,
    /// 0 disables the slideshow.
    pub slideshow_seconds: u32,
    pub collection: Vec<String>,
}

impl Default for WallpaperSettings {
    fn default() -> Self {
        Self {
            path: "aurora".into(),
            mode: "fill".into(),
            slideshow_seconds: 0,
            collection: Vec::new(),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub mode: ThemeMode,
    pub accent: Rgba,
    pub preset: String,
    /// Values the user has edited by hand. They are used only when this is true,
    /// so a preset keeps following the light or dark mode.
    pub custom_glass: bool,
    pub glass: GlassParams,
    pub typography: Typography,
    pub wallpaper: WallpaperSettings,
    pub cursor_theme: String,
    pub cursor_size: u8,
    pub icon_theme: String,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            mode: ThemeMode::Dark,
            accent: Rgba::rgb(0x35, 0x85, 0xFF),
            preset: "default".into(),
            custom_glass: false,
            glass: GlassParams::default(),
            typography: Typography::default(),
            wallpaper: WallpaperSettings::default(),
            cursor_theme: "cobalt".into(),
            cursor_size: 24,
            icon_theme: "lucide".into(),
        }
    }
}

/// Power and performance profile. Nothing here overclocks hardware.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PowerProfile {
    PowerSaving,
    #[default]
    Balanced,
    Performance,
    Custom,
}

impl PowerProfile {
    pub const ALL: [PowerProfile; 4] = [
        PowerProfile::PowerSaving,
        PowerProfile::Balanced,
        PowerProfile::Performance,
        PowerProfile::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            PowerProfile::PowerSaving => "power-saving",
            PowerProfile::Balanced => "balanced",
            PowerProfile::Performance => "performance",
            PowerProfile::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PowerProfile::PowerSaving => "Power Saving",
            PowerProfile::Balanced => "Balanced",
            PowerProfile::Performance => "Performance",
            PowerProfile::Custom => "Custom",
        }
    }

    /// Plain-language description of what the profile changes.
    pub fn description(self) -> &'static str {
        match self {
            PowerProfile::PowerSaving => {
                "Lowers the CPU energy preference and caps the GPU clock. Best for battery use."
            }
            PowerProfile::Balanced => {
                "Lets the hardware choose its own clocks. Good for most work."
            }
            PowerProfile::Performance => {
                "Asks the CPU and GPU to hold their highest sustained clocks. Uses more power."
            }
            PowerProfile::Custom => "Uses the values you set yourself.",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GamingSettings {
    pub profile: PowerProfile,
    pub gamemode: bool,
    pub mangohud: bool,
    pub gamescope: bool,
    /// Offer the controller-first session at login.
    pub gaming_session: bool,
    pub show_fps: bool,
    pub reduce_effects_in_game: bool,
}

impl Default for GamingSettings {
    fn default() -> Self {
        Self {
            profile: PowerProfile::Balanced,
            gamemode: true,
            mangohud: false,
            gamescope: false,
            gaming_session: false,
            show_fps: false,
            reduce_effects_in_game: true,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AccessibilitySettings {
    pub text_scale: f32,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub reduce_transparency: bool,
    pub large_cursor: bool,
    pub screen_reader_hints: bool,
    /// Keyboard focus is always drawn. Included so the value is documented.
    pub show_focus_ring: bool,
}

impl Default for AccessibilitySettings {
    fn default() -> Self {
        Self {
            text_scale: 1.0,
            high_contrast: false,
            reduced_motion: false,
            reduce_transparency: false,
            large_cursor: false,
            screen_reader_hints: true,
            show_focus_ring: true,
        }
    }
}

/// A per-application permission decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    #[default]
    Ask,
    Allow,
    Deny,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacySettings {
    pub microphone: BTreeMap<String, Permission>,
    pub camera: BTreeMap<String, Permission>,
    pub background_apps: bool,
    /// Off by default. There is no telemetry endpoint in this project.
    pub diagnostics: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            microphone: BTreeMap::new(),
            camera: BTreeMap::new(),
            background_apps: true,
            diagnostics: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
    Development,
}

impl UpdateChannel {
    pub const ALL: [UpdateChannel; 3] = [
        UpdateChannel::Stable,
        UpdateChannel::Beta,
        UpdateChannel::Development,
    ];
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    pub channel: UpdateChannel,
    /// Check for operating-system updates on a timer.
    pub auto_check: bool,
    /// Download in the background. Installation always needs a click.
    pub auto_download: bool,
    /// Keep this many previous deployments for rollback.
    pub keep_deployments: u8,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            channel: UpdateChannel::Stable,
            auto_check: true,
            auto_download: false,
            keep_deployments: 3,
        }
    }
}

/// All settings.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub appearance: AppearanceSettings,
    pub desktop: DesktopSettings,
    pub gaming: GamingSettings,
    pub accessibility: AccessibilitySettings,
    /// Animation speed, intensity and per-category switches. The shell reads it
    /// on every frame, so a change applies without a restart.
    pub motion: MotionSettings,
    pub privacy: PrivacySettings,
    pub updates: UpdateSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            appearance: AppearanceSettings::default(),
            desktop: DesktopSettings::default(),
            gaming: GamingSettings::default(),
            accessibility: AccessibilitySettings::default(),
            motion: MotionSettings::default(),
            privacy: PrivacySettings::default(),
            updates: UpdateSettings::default(),
        }
    }
}

/// Desktop layout presets. Every preset only sets layout, never identity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayoutPreset {
    DefaultGaming,
    Minimal,
    Compact,
    Floating,
    Productivity,
}

impl LayoutPreset {
    pub const ALL: [LayoutPreset; 5] = [
        LayoutPreset::DefaultGaming,
        LayoutPreset::Minimal,
        LayoutPreset::Compact,
        LayoutPreset::Floating,
        LayoutPreset::Productivity,
    ];

    pub fn id(self) -> &'static str {
        match self {
            LayoutPreset::DefaultGaming => "default-gaming",
            LayoutPreset::Minimal => "minimal",
            LayoutPreset::Compact => "compact",
            LayoutPreset::Floating => "floating",
            LayoutPreset::Productivity => "productivity",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LayoutPreset::DefaultGaming => "Default Gaming",
            LayoutPreset::Minimal => "Minimal",
            LayoutPreset::Compact => "Compact",
            LayoutPreset::Floating => "Floating",
            LayoutPreset::Productivity => "Productivity",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }
}

impl Settings {
    /// Force every value into its valid range and apply accessibility overrides.
    pub fn clamped(mut self) -> Self {
        self.schema_version = SCHEMA_VERSION;
        self.appearance.glass = self.appearance.glass.clamped();
        self.appearance.typography = self.appearance.typography.clamped();
        self.appearance.cursor_size = self.appearance.cursor_size.clamp(16, 96);
        if !matches!(
            self.appearance.wallpaper.mode.as_str(),
            "fill" | "fit" | "stretch" | "center" | "tile"
        ) {
            self.appearance.wallpaper.mode = "fill".into();
        }
        if GlassPreset::from_id(&self.appearance.preset).is_none() {
            self.appearance.preset = "custom".into();
        }

        self.desktop.panel.size = self.desktop.panel.size.clamp(24.0, 72.0);
        self.desktop.dock.size = self.desktop.dock.size.clamp(44.0, 120.0);
        self.desktop.dock.icon_size = self.desktop.dock.icon_size.clamp(16.0, 96.0);
        self.desktop.dock.spacing = self.desktop.dock.spacing.clamp(0.0, 32.0);
        self.desktop.launcher.grid_columns = self.desktop.launcher.grid_columns.clamp(3, 10);
        for widget in &mut self.desktop.widgets {
            widget.x = widget.x.clamp(0.0, 1.0);
            widget.y = widget.y.clamp(0.0, 1.0);
            widget.scale = widget.scale.clamp(0.5, 3.0);
        }

        self.accessibility.text_scale = self.accessibility.text_scale.clamp(0.8, 2.0);
        self.updates.keep_deployments = self.updates.keep_deployments.clamp(1, 10);
        self.motion = self.motion.clone().clamped();

        // Accessibility overrides win over decorative settings.
        self.appearance.typography.scale = self.accessibility.text_scale;
        if self.accessibility.reduced_motion {
            self.motion.reduced_motion = true;
        }
        if self.accessibility.reduce_transparency {
            self.appearance.glass.transparency = 0.0;
            self.appearance.glass.blur_radius = 0.0;
        }
        self
    }

    /// Resolve the concrete theme for this settings set.
    pub fn theme(&self, session_prefers_dark: bool) -> Theme {
        let mode = self.appearance.mode.resolve(session_prefers_dark);
        let preset = GlassPreset::from_id(&self.appearance.preset).unwrap_or(GlassPreset::Default);
        let mut theme = Theme::build(mode, self.appearance.accent, preset);
        // Only a hand-edited glass table overrides the preset, and only after the
        // user has actually edited it. Otherwise light mode would inherit the
        // stored dark tint from a previous session.
        if self.appearance.custom_glass {
            theme.glass = self.appearance.glass.clamped();
        }
        theme.typography = self.appearance.typography.clone().clamped();
        if self.accessibility.reduce_transparency || self.accessibility.reduced_motion {
            if self.accessibility.reduce_transparency {
                theme.glass = theme.glass.without_blur();
            }
            theme.glass.reflection = if self.accessibility.reduced_motion {
                0.0
            } else {
                theme.glass.reflection
            };
        }
        theme
    }

    /// Apply a layout preset to panel, dock and launcher settings.
    pub fn apply_layout_preset(&mut self, preset: LayoutPreset) {
        match preset {
            LayoutPreset::DefaultGaming => {
                self.desktop.panel.position = Edge::Top;
                self.desktop.panel.size = 34.0;
                self.desktop.panel.autohide = false;
                self.desktop.dock = DockSettings::default();
                self.desktop.launcher.layout = LauncherLayout::Grid;
            }
            LayoutPreset::Minimal => {
                self.desktop.panel.autohide = true;
                self.desktop.panel.show_tray = false;
                self.desktop.dock.visible = false;
                self.desktop.launcher.layout = LauncherLayout::List;
            }
            LayoutPreset::Compact => {
                self.desktop.panel.size = 26.0;
                self.desktop.dock.size = 52.0;
                self.desktop.dock.icon_size = 34.0;
                self.desktop.dock.spacing = 4.0;
                self.desktop.launcher.layout = LauncherLayout::Compact;
                self.desktop.launcher.grid_columns = 8;
            }
            LayoutPreset::Floating => {
                self.desktop.panel.position = Edge::Left;
                self.desktop.panel.size = 52.0;
                self.desktop.dock.position = Edge::Bottom;
                self.desktop.dock.spacing = 16.0;
                self.appearance.glass.corner_radius = 26.0;
            }
            LayoutPreset::Productivity => {
                self.desktop.panel.position = Edge::Top;
                self.desktop.panel.show_status = true;
                self.desktop.dock.position = Edge::Left;
                self.desktop.dock.size = 60.0;
                self.desktop.dock.autohide = true;
                self.desktop.launcher.grid_columns = 5;
            }
        }
        *self = self.clone().clamped();
    }
}

/// Reads and writes the settings file with atomic replacement.
#[derive(Clone, Debug)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The default location: `$XDG_CONFIG_HOME/cobalt-os/settings.toml`.
    pub fn default_location() -> Self {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(base.join("cobalt-os").join("settings.toml"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load settings. A missing file is not an error: defaults are returned.
    pub fn load(&self) -> Result<Settings, ConfigError> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(parse(&text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(source) => Err(ConfigError::Read {
                path: self.path.clone(),
                source,
            }),
        }
    }

    /// Write settings atomically: write a temporary file, then rename it.
    pub fn save(&self, settings: &Settings) -> Result<(), ConfigError> {
        let settings = settings.clone().clamped();
        let text = toml::to_string_pretty(&settings)?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|source| ConfigError::Write {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let tmp = self.path.with_extension("toml.tmp");
        fs::write(&tmp, text).map_err(|source| ConfigError::Write {
            path: tmp.clone(),
            source,
        })?;
        fs::rename(&tmp, &self.path).map_err(|source| ConfigError::Write {
            path: self.path.clone(),
            source,
        })
    }
}

/// Parse a settings document, filling missing fields with defaults.
pub fn parse(text: &str) -> Settings {
    let mut settings: Settings = toml::from_str(text).unwrap_or_default();
    migrate(&mut settings);
    settings.clamped()
}

/// Upgrade an older settings document in place.
fn migrate(settings: &mut Settings) {
    if settings.schema_version < SCHEMA_VERSION {
        settings.schema_version = SCHEMA_VERSION;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_stable() {
        let s = Settings::default().clamped();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn round_trip_through_toml() {
        let mut s = Settings::default();
        s.appearance.accent = Rgba::from_hex("#35C98A").unwrap();
        s.desktop.launcher.grid_columns = 7;
        s.gaming.profile = PowerProfile::Performance;
        let text = toml::to_string_pretty(&s).unwrap();
        let back = parse(&text);
        assert_eq!(back, s);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let s = parse("schema_version = 1\n");
        assert_eq!(s, Settings::default());
        let s = parse("");
        assert_eq!(s.desktop.panel.position, Edge::Top);
    }

    #[test]
    fn invalid_values_are_clamped() {
        let text = r##"
schema_version = 1
[appearance]
accent = "#123456"
[appearance.glass]
transparency = 9.0
blur_radius = -4.0
[desktop.panel]
size = 900.0
[desktop.dock]
icon_size = 1.0
[accessibility]
text_scale = 12.0
[updates]
keep_deployments = 0
"##;
        let s = parse(text);
        assert_eq!(s.appearance.accent, Rgba::rgb(0x12, 0x34, 0x56));
        // 9.0 is above the maximum transparency of 1.0.
        assert_eq!(s.appearance.glass.transparency, 1.0);
        assert_eq!(s.desktop.panel.size, 72.0);
        assert_eq!(s.desktop.dock.icon_size, 16.0);
        assert_eq!(s.accessibility.text_scale, 2.0);
        assert_eq!(s.updates.keep_deployments, 1);
    }

    #[test]
    fn text_scale_from_accessibility_reaches_typography() {
        let mut s = Settings::default();
        s.accessibility.text_scale = 1.5;
        let s = s.clamped();
        assert_eq!(s.appearance.typography.scale, 1.5);
        let theme = s.theme(true);
        assert_eq!(theme.typography.scale, 1.5);
    }

    #[test]
    fn reduce_transparency_removes_glass() {
        let mut s = Settings::default();
        s.accessibility.reduce_transparency = true;
        let s = s.clamped();
        assert_eq!(s.appearance.glass.transparency, 0.0);
        assert_eq!(s.theme(true).glass.blur_radius, 0.0);
    }

    #[test]
    fn light_mode_glass_comes_from_the_preset() {
        let mut s = Settings::default();
        s.appearance.mode = ThemeMode::Light;
        let theme = s.clone().clamped().theme(false);
        assert!(
            theme.glass.tint.relative_luminance() > 0.7,
            "light theme inherited a dark tint: {}",
            theme.glass.tint
        );
        // A user who edits the glass keeps those values.
        s.appearance.custom_glass = true;
        s.appearance.glass.tint = Rgba::rgb(0x20, 0x30, 0x40);
        let theme = s.clamped().theme(false);
        assert_eq!(theme.glass.tint, Rgba::rgb(0x20, 0x30, 0x40));
    }

    #[test]
    fn unknown_preset_is_marked_custom() {
        let s = parse("[appearance]\npreset = \"does-not-exist\"\n");
        assert_eq!(s.appearance.preset, "custom");
    }

    #[test]
    fn every_layout_preset_changes_something_and_stays_valid() {
        let mut s = Settings::default();
        for preset in LayoutPreset::ALL {
            let before = s.clone();
            s.apply_layout_preset(preset);
            if preset != LayoutPreset::DefaultGaming {
                assert_ne!(s, before, "preset {} did nothing", preset.id());
            }
            assert_eq!(
                s.clone().clamped(),
                s,
                "preset {} was not clamped",
                preset.id()
            );
            assert_eq!(LayoutPreset::from_id(preset.id()), Some(preset));
        }
    }

    #[test]
    fn store_returns_defaults_when_file_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("settings.toml"));
        assert_eq!(store.load().unwrap(), Settings::default());
    }

    #[test]
    fn store_saves_and_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("nested").join("settings.toml"));
        let mut s = Settings::default();
        s.appearance.accent = Rgba::from_hex("#EF6262").unwrap();
        store.save(&s).unwrap();
        assert!(store.path().exists());
        assert!(!store.path().with_extension("toml.tmp").exists());
        assert_eq!(store.load().unwrap(), s.clamped());
    }

    #[test]
    fn store_reports_a_corrupt_file_as_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "this is [ not toml").unwrap();
        let store = SettingsStore::new(&path);
        // A corrupt file must not stop the user from logging in.
        assert_eq!(store.load().unwrap(), Settings::default());
    }

    #[test]
    fn a_file_without_a_motion_section_still_loads() {
        // Version 1 files have no [motion] table. They must keep working.
        let text = "schema_version = 1\n[appearance]\nmode = \"light\"\n";
        let s = parse(text);
        assert_eq!(s.schema_version, SCHEMA_VERSION);
        assert_eq!(s.appearance.mode, ThemeMode::Light);
        assert_eq!(s.motion, MotionSettings::default());
    }

    #[test]
    fn reduced_motion_wins_over_the_motion_section() {
        let mut s = Settings::default();
        s.motion.reduced_motion = false;
        s.accessibility.reduced_motion = true;
        let s = s.clamped();
        assert!(s.motion.reduced_motion);
        assert_eq!(
            s.motion
                .duration(200, system_anim::MotionCategory::Launcher),
            None
        );
    }

    #[test]
    fn motion_values_are_clamped() {
        let s = parse("[motion]\nspeed = 99.0\nintensity = -2.0\n");
        assert_eq!(s.motion.speed, 3.0);
        assert_eq!(s.motion.intensity, 0.0);
    }

    #[test]
    fn permissions_are_explicit_by_default() {
        let p = PrivacySettings::default();
        assert!(!p.diagnostics);
        assert_eq!(Permission::default(), Permission::Ask);
    }
}
