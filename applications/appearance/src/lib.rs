//! The Appearance application.
//!
//! Every control here writes a field that the desktop already reads: the theme
//! tokens in `system-theme`, the settings in `system-config`, the motion policy
//! in `system-anim`. Saving goes through the one settings file, so the running
//! session sees the change on its next poll and redraws. There is no second copy
//! of the settings and no preview-only state.
//!
//! The window is built by `gtk_ui` on Linux. The model is portable and tested
//! everywhere.

#[cfg(target_os = "linux")]
pub mod gtk_ui;

use std::path::Path;
use system_anim::MotionCategory;
use system_config::{ConfigError, Edge, LayoutPreset, Settings, SettingsStore};
use system_theme::{GlassPreset, Rgba, ThemeMode};

/// One selectable value of a choice row.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Choice {
    pub id: String,
    pub label: String,
}

impl Choice {
    fn new(id: &str, label: &str) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
        }
    }
}

/// One control in the Appearance window.
#[derive(Clone, PartialEq, Debug)]
pub enum Control {
    Toggle {
        id: String,
        title: String,
        subtitle: String,
        value: bool,
    },
    Number {
        id: String,
        title: String,
        subtitle: String,
        min: f32,
        max: f32,
        step: f32,
        value: f32,
    },
    Choice {
        id: String,
        title: String,
        subtitle: String,
        options: Vec<Choice>,
        selected: String,
    },
    Text {
        id: String,
        title: String,
        subtitle: String,
        value: String,
    },
}

impl Control {
    pub fn id(&self) -> &str {
        match self {
            Control::Toggle { id, .. }
            | Control::Number { id, .. }
            | Control::Choice { id, .. }
            | Control::Text { id, .. } => id,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Control::Toggle { title, .. }
            | Control::Number { title, .. }
            | Control::Choice { title, .. }
            | Control::Text { title, .. } => title,
        }
    }

    pub fn subtitle(&self) -> &str {
        match self {
            Control::Toggle { subtitle, .. }
            | Control::Number { subtitle, .. }
            | Control::Choice { subtitle, .. }
            | Control::Text { subtitle, .. } => subtitle,
        }
    }
}

/// A titled group of controls.
#[derive(Clone, PartialEq, Debug)]
pub struct Section {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub controls: Vec<Control>,
}

/// The values a control can be given.
#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Toggle(bool),
    Number(f32),
    /// The option id from the control's own list.
    Choice(String),
    Text(String),
}

/// Ids of the layout presets. "custom" means the current values match none.
pub const CUSTOM_LAYOUT: &str = "custom";

/// The accent colours the window offers.
pub const ACCENTS: [(&str, &str, u32); 6] = [
    ("blue", "Electric Blue", 0x35_85_FF),
    ("mint", "Mint", 0x35_C9_8A),
    ("rose", "Rose", 0xEF_62_62),
    ("amber", "Amber", 0xF2_B2_3A),
    ("violet", "Violet", 0xA0_6B_FF),
    ("teal", "Teal", 0x22_B8_CF),
];

/// The settings model behind the window.
#[derive(Clone, Debug)]
pub struct AppearanceModel {
    settings: Settings,
    sections: Vec<Section>,
}

impl AppearanceModel {
    pub fn new(settings: Settings) -> Self {
        let settings = settings.clamped();
        let mut model = Self {
            settings,
            sections: Vec::new(),
        };
        model.rebuild();
        model
    }

    /// Load the settings file. A missing or corrupt file gives defaults, which
    /// is what the rest of the desktop does too.
    pub fn load(store: &SettingsStore) -> Self {
        let settings = store.load().unwrap_or_default();
        Self::new(settings)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    pub fn section(&self, id: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.id == id)
    }

    pub fn control(&self, id: &str) -> Option<&Control> {
        self.sections
            .iter()
            .flat_map(|s| s.controls.iter())
            .find(|c| c.id() == id)
    }

    pub fn control_count(&self) -> usize {
        self.sections.iter().map(|s| s.controls.len()).sum()
    }

    /// The layout preset the current values match, or `None` for Custom.
    pub fn layout_preset(&self) -> Option<LayoutPreset> {
        let mut probe = self.settings.clone();
        for preset in LayoutPreset::ALL {
            probe.apply_layout_preset(preset);
            if probe == self.settings {
                return Some(preset);
            }
            probe = self.settings.clone();
        }
        None
    }

    /// Apply a value and clamp the result. Returns true when something changed.
    ///
    /// An unknown id or a value that the settings would reject changes nothing,
    /// so a bad value from the window or a hand edit cannot break the desktop.
    pub fn set(&mut self, id: &str, value: Value) -> Result<bool, String> {
        let before = self.settings.clone();
        self.apply(id, value)?;
        self.settings = self.settings.clone().clamped();
        if self.settings == before {
            return Ok(false);
        }
        self.rebuild();
        Ok(true)
    }

    fn apply(&mut self, id: &str, value: Value) -> Result<(), String> {
        let s = &mut self.settings;
        match (id, value) {
            ("theme.mode", Value::Choice(mode)) => {
                s.appearance.mode = match mode.as_str() {
                    "light" => ThemeMode::Light,
                    "dark" => ThemeMode::Dark,
                    "auto" => ThemeMode::Auto,
                    other => return Err(format!("unknown theme mode: {other}")),
                }
            }
            ("accent.preset", Value::Choice(accent)) => {
                let (_, _, rgb) = ACCENTS
                    .iter()
                    .find(|(name, _, _)| *name == accent)
                    .ok_or_else(|| format!("unknown accent: {accent}"))?;
                s.appearance.accent = Rgba::rgb(
                    ((rgb >> 16) & 0xFF) as u8,
                    ((rgb >> 8) & 0xFF) as u8,
                    (rgb & 0xFF) as u8,
                );
            }
            ("accent.custom", Value::Text(hex)) => {
                s.appearance.accent = Rgba::from_hex(&hex).map_err(|e| e.to_string())?;
            }
            ("glass.preset", Value::Choice(preset)) => {
                let preset = GlassPreset::from_id(&preset)
                    .ok_or_else(|| format!("unknown glass preset: {preset}"))?;
                s.appearance.preset = preset.id().to_string();
                s.appearance.glass = preset.params();
                s.appearance.custom_glass = false;
            }
            ("glass.transparency", Value::Number(v)) => {
                s.appearance.glass.transparency = v;
                s.appearance.custom_glass = true;
            }
            ("glass.blur", Value::Number(v)) => {
                s.appearance.glass.blur_radius = v;
                s.appearance.custom_glass = true;
            }
            ("glass.tint", Value::Text(hex)) => {
                s.appearance.glass.tint = Rgba::from_hex(&hex).map_err(|e| e.to_string())?;
                s.appearance.custom_glass = true;
            }
            ("type.interface", Value::Text(name)) => s.appearance.typography.ui_family = name,
            ("type.mono", Value::Text(name)) => s.appearance.typography.mono_family = name,
            ("type.base_size", Value::Number(v)) => s.appearance.typography.base_size = v,
            ("type.scale", Value::Number(v)) => s.accessibility.text_scale = v,
            ("icons.size", Value::Number(v)) => s.desktop.dock.icon_size = v,
            ("desktop.layout", Value::Choice(preset)) => {
                if preset == CUSTOM_LAYOUT {
                    // Custom is a label for the current values, not a preset.
                } else {
                    let preset = LayoutPreset::from_id(&preset)
                        .ok_or_else(|| format!("unknown layout preset: {preset}"))?;
                    s.apply_layout_preset(preset);
                }
            }
            ("panel.position", Value::Choice(edge)) => {
                s.desktop.panel.position = parse_edge(&edge)?
            }
            ("panel.size", Value::Number(v)) => s.desktop.panel.size = v,
            ("panel.autohide", Value::Toggle(v)) => s.desktop.panel.autohide = v,
            ("panel.clock", Value::Toggle(v)) => s.desktop.panel.show_clock = v,
            ("panel.status", Value::Toggle(v)) => s.desktop.panel.show_status = v,
            ("dock.visible", Value::Toggle(v)) => s.desktop.dock.visible = v,
            ("dock.position", Value::Choice(edge)) => s.desktop.dock.position = parse_edge(&edge)?,
            ("dock.size", Value::Number(v)) => s.desktop.dock.size = v,
            ("dock.icon_size", Value::Number(v)) => s.desktop.dock.icon_size = v,
            ("dock.spacing", Value::Number(v)) => s.desktop.dock.spacing = v,
            ("dock.autohide", Value::Toggle(v)) => s.desktop.dock.autohide = v,
            ("motion.speed", Value::Number(v)) => s.motion.speed = v,
            ("motion.intensity", Value::Number(v)) => s.motion.intensity = v,
            ("motion.reduced", Value::Toggle(v)) => {
                // Accessibility is the authority, so the two stay in step and
                // turning the switch off really turns motion back on.
                s.accessibility.reduced_motion = v;
                s.motion.reduced_motion = v;
            }
            ("a11y.reduce_transparency", Value::Toggle(v)) => {
                s.accessibility.reduce_transparency = v
            }
            (id, Value::Toggle(v)) if id.starts_with("motion.category.") => {
                let wanted = id.strip_prefix("motion.category.").unwrap_or_default();
                let category = MotionCategory::ALL
                    .into_iter()
                    .find(|c| c.id() == wanted)
                    .ok_or_else(|| format!("unknown motion category: {id}"))?;
                s.motion.disabled.retain(|c| *c != category);
                if !v {
                    s.motion.disabled.push(category);
                }
            }
            (id, value) => {
                return Err(format!(
                    "no such setting: {id} ({})",
                    match value {
                        Value::Toggle(_) => "toggle",
                        Value::Number(_) => "number",
                        Value::Choice(_) => "choice",
                        Value::Text(_) => "text",
                    }
                ))
            }
        }
        Ok(())
    }

    /// Rebuild the control list from the current settings.
    fn rebuild(&mut self) {
        let s = &self.settings;
        let accent_selected = ACCENTS
            .iter()
            .find(|(_, _, rgb)| {
                let c = Rgba::rgb(
                    ((rgb >> 16) & 0xFF) as u8,
                    ((rgb >> 8) & 0xFF) as u8,
                    (rgb & 0xFF) as u8,
                );
                c == s.appearance.accent
            })
            .map(|(id, _, _)| *id)
            .unwrap_or("custom");

        let layout_selected = self
            .layout_preset()
            .map(|p| p.id())
            .unwrap_or(CUSTOM_LAYOUT);

        let mut sections = vec![Section {
            id: "theme",
            title: "Theme",
            description: "Colours for every Cobalt OS window and surface.",
            controls: vec![
                Control::Choice {
                    id: "theme.mode".into(),
                    title: "Mode".into(),
                    subtitle: "Automatic follows the session's light or dark preference.".into(),
                    options: vec![
                        Choice::new("light", "Light"),
                        Choice::new("dark", "Dark"),
                        Choice::new("auto", "Automatic"),
                    ],
                    selected: match s.appearance.mode {
                        ThemeMode::Light => "light",
                        ThemeMode::Dark => "dark",
                        ThemeMode::Auto => "auto",
                    }
                    .into(),
                },
                Control::Choice {
                    id: "accent.preset".into(),
                    title: "Accent colour".into(),
                    subtitle: "Used for focus, selection and small highlights.".into(),
                    options: ACCENTS
                        .iter()
                        .map(|(id, label, _)| Choice::new(id, label))
                        .chain(std::iter::once(Choice::new("custom", "Custom")))
                        .collect(),
                    selected: accent_selected.to_string(),
                },
                Control::Text {
                    id: "accent.custom".into(),
                    title: "Custom accent".into(),
                    subtitle: "A hex colour such as #35C98A.".into(),
                    value: s.appearance.accent.to_hex(),
                },
            ],
        }];

        sections.push(Section {
            id: "glass",
            title: "Glass",
            description: "Frosted surfaces, their transparency and their blur.",
            controls: vec![
                Control::Choice {
                    id: "glass.preset".into(),
                    title: "Glass preset".into(),
                    subtitle: "A preset sets transparency, blur, tint and radius together.".into(),
                    options: GlassPreset::ALL
                        .iter()
                        .map(|p| Choice::new(p.id(), &title_case(p.id())))
                        .chain(std::iter::once(Choice::new("custom", "Custom")))
                        .collect(),
                    selected: s.appearance.preset.clone(),
                },
                Control::Number {
                    id: "glass.transparency".into(),
                    title: "Transparency".into(),
                    subtitle: "0 is a solid surface, 1 is clear glass.".into(),
                    min: 0.0,
                    max: 1.0,
                    step: 0.02,
                    value: s.appearance.glass.transparency,
                },
                Control::Number {
                    id: "glass.blur".into(),
                    title: "Blur".into(),
                    subtitle: "Backdrop blur radius in pixels.".into(),
                    min: 0.0,
                    max: 40.0,
                    step: 1.0,
                    value: s.appearance.glass.blur_radius,
                },
                Control::Text {
                    id: "glass.tint".into(),
                    title: "Surface tint".into(),
                    subtitle: "The colour the glass lays over the backdrop.".into(),
                    value: s.appearance.glass.tint.to_hex(),
                },
            ],
        });

        sections.push(Section {
            id: "typography",
            title: "Typography",
            description: "Interface text, code text and text size.",
            controls: vec![
                Control::Text {
                    id: "type.interface".into(),
                    title: "Interface font".into(),
                    subtitle: "The font family for GTK applications.".into(),
                    value: s.appearance.typography.ui_family.clone(),
                },
                Control::Text {
                    id: "type.mono".into(),
                    title: "Monospace font".into(),
                    subtitle: "Used for code and terminals.".into(),
                    value: s.appearance.typography.mono_family.clone(),
                },
                Control::Number {
                    id: "type.base_size".into(),
                    title: "Font size".into(),
                    subtitle: "Base size in pixels for the desktop shell.".into(),
                    min: 9.0,
                    max: 24.0,
                    step: 1.0,
                    value: s.appearance.typography.base_size,
                },
                Control::Number {
                    id: "type.scale".into(),
                    title: "Text scaling".into(),
                    subtitle: "1.0 is 100 %. Applies to the whole interface.".into(),
                    min: 0.8,
                    max: 2.0,
                    step: 0.05,
                    value: s.accessibility.text_scale,
                },
            ],
        });

        sections.push(Section {
            id: "icons",
            title: "Icons",
            description: "Icon size on the dock and in the launcher.",
            controls: vec![Control::Number {
                id: "icons.size".into(),
                title: "Icon size".into(),
                subtitle: "Dock icon size in pixels.".into(),
                min: 16.0,
                max: 96.0,
                step: 2.0,
                value: s.desktop.dock.icon_size,
            }],
        });

        sections.push(Section {
            id: "desktop",
            title: "Desktop",
            description: "Panel, dock and layout preset.",
            controls: vec![
                Control::Choice {
                    id: "desktop.layout".into(),
                    title: "Layout preset".into(),
                    subtitle: "Sets the panel and dock together; Custom keeps your values.".into(),
                    options: LayoutPreset::ALL
                        .iter()
                        .map(|p| Choice::new(p.id(), p.label()))
                        .chain(std::iter::once(Choice::new(CUSTOM_LAYOUT, "Custom")))
                        .collect(),
                    selected: layout_selected.to_string(),
                },
                Control::Choice {
                    id: "panel.position".into(),
                    title: "Panel position".into(),
                    subtitle: "The screen edge the panel is attached to.".into(),
                    options: edge_choices(),
                    selected: s.desktop.panel.position.id().into(),
                },
                Control::Number {
                    id: "panel.size".into(),
                    title: "Panel size".into(),
                    subtitle: "Thickness of the panel in pixels.".into(),
                    min: 24.0,
                    max: 72.0,
                    step: 1.0,
                    value: s.desktop.panel.size,
                },
                Control::Toggle {
                    id: "panel.autohide".into(),
                    title: "Hide the panel when not in use".into(),
                    subtitle: "A hidden panel does not reserve screen space.".into(),
                    value: s.desktop.panel.autohide,
                },
                Control::Toggle {
                    id: "panel.clock".into(),
                    title: "Show the clock".into(),
                    subtitle: "Time and date in the middle of the panel.".into(),
                    value: s.desktop.panel.show_clock,
                },
                Control::Toggle {
                    id: "panel.status".into(),
                    title: "Show status icons".into(),
                    subtitle: "Volume, network, Bluetooth and notifications.".into(),
                    value: s.desktop.panel.show_status,
                },
                Control::Toggle {
                    id: "dock.visible".into(),
                    title: "Show the dock".into(),
                    subtitle: "A hidden dock takes no space and has no surface.".into(),
                    value: s.desktop.dock.visible,
                },
                Control::Choice {
                    id: "dock.position".into(),
                    title: "Dock position".into(),
                    subtitle: "The edge the dock is centred on.".into(),
                    options: edge_choices(),
                    selected: s.desktop.dock.position.id().into(),
                },
                Control::Number {
                    id: "dock.size".into(),
                    title: "Dock size".into(),
                    subtitle: "Height of the dock in pixels.".into(),
                    min: 44.0,
                    max: 120.0,
                    step: 2.0,
                    value: s.desktop.dock.size,
                },
                Control::Number {
                    id: "dock.icon_size".into(),
                    title: "Dock icon size".into(),
                    subtitle: "Dock icon size in pixels.".into(),
                    min: 16.0,
                    max: 96.0,
                    step: 2.0,
                    value: s.desktop.dock.icon_size,
                },
                Control::Number {
                    id: "dock.spacing".into(),
                    title: "Dock spacing".into(),
                    subtitle: "Space between dock icons in pixels.".into(),
                    min: 0.0,
                    max: 32.0,
                    step: 1.0,
                    value: s.desktop.dock.spacing,
                },
                Control::Toggle {
                    id: "dock.autohide".into(),
                    title: "Hide the dock when not in use".into(),
                    subtitle: "The session keeps the surface and fades the dock in.".into(),
                    value: s.desktop.dock.autohide,
                },
            ],
        });

        let mut motion_controls = vec![
            Control::Number {
                id: "motion.speed".into(),
                title: "Animation speed".into(),
                subtitle: "1.0 is normal, 3.0 is three times faster.".into(),
                min: 0.25,
                max: 3.0,
                step: 0.05,
                value: s.motion.speed,
            },
            Control::Number {
                id: "motion.intensity".into(),
                title: "Animation intensity".into(),
                subtitle: "How far surfaces travel when they move.".into(),
                min: 0.0,
                max: 1.0,
                step: 0.05,
                value: s.motion.intensity,
            },
            Control::Toggle {
                id: "motion.reduced".into(),
                title: "Reduce motion".into(),
                subtitle: "Every animation becomes an instant state change.".into(),
                value: s.accessibility.reduced_motion,
            },
        ];
        for category in MotionCategory::ALL {
            motion_controls.push(Control::Toggle {
                id: format!("motion.category.{}", category.id()),
                title: format!("Animate {}", category.id()),
                subtitle: format!("Turn {} animations off on their own.", category.id()),
                value: s.motion.allows(category),
            });
        }
        motion_controls.push(Control::Toggle {
            id: "a11y.reduce_transparency".into(),
            title: "Reduce transparency".into(),
            subtitle: "Removes glass and blur from every surface.".into(),
            value: s.accessibility.reduce_transparency,
        });
        sections.push(Section {
            id: "motion",
            title: "Motion",
            description: "Animation speed, per-category switches and accessibility.",
            controls: motion_controls,
        });

        self.sections = sections;
    }
}

fn edge_choices() -> Vec<Choice> {
    Edge::ALL
        .iter()
        .map(|e| Choice::new(e.id(), &title_case(e.id())))
        .collect()
}

fn parse_edge(id: &str) -> Result<Edge, String> {
    Edge::ALL
        .into_iter()
        .find(|e| e.id() == id)
        .ok_or_else(|| format!("unknown edge: {id}"))
}

fn title_case(id: &str) -> String {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// The application state: a model plus the file it is saved to.
pub struct AppearanceApp {
    model: AppearanceModel,
    store: SettingsStore,
    status: String,
}

impl AppearanceApp {
    pub fn open(store: SettingsStore) -> Self {
        let model = AppearanceModel::load(&store);
        Self {
            model,
            store,
            status: String::new(),
        }
    }

    pub fn model(&self) -> &AppearanceModel {
        &self.model
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn settings_path(&self) -> &Path {
        self.store.path()
    }

    /// Change one setting and save it.
    ///
    /// The desktop session watches this file, so the change reaches the panel and
    /// the dock without a restart. A save that fails leaves the old file in place
    /// and reports the reason.
    pub fn set(&mut self, id: &str, value: Value) -> Result<bool, String> {
        let changed = self.model.set(id, value)?;
        if !changed {
            return Ok(false);
        }
        match self.store.save(self.model.settings()) {
            Ok(()) => {
                self.status.clear();
                Ok(true)
            }
            Err(error) => {
                self.status = format!("Settings were not saved: {error}");
                Err(self.status.clone())
            }
        }
    }

    /// Save the current values again, for example after a failed write.
    pub fn save(&mut self) -> Result<(), ConfigError> {
        self.store.save(self.model.settings())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn every_section_is_present() {
        let model = AppearanceModel::new(Settings::default());
        for id in ["theme", "glass", "typography", "icons", "desktop", "motion"] {
            assert!(model.section(id).is_some(), "missing section {id}");
        }
        assert!(model.control_count() >= 25);
    }

    #[test]
    fn every_control_id_is_unique() {
        let model = AppearanceModel::new(Settings::default());
        let mut ids: Vec<&str> = model
            .sections()
            .iter()
            .flat_map(|s| s.controls.iter())
            .map(|c| c.id())
            .collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "a control id is used twice");
    }

    /// The acceptance rule: no control may change only its own display.
    #[test]
    fn every_control_changes_the_settings() {
        let base = AppearanceModel::new(Settings::default());
        for control in base.sections().iter().flat_map(|s| s.controls.iter()) {
            let id = control.id().to_string();
            let value = alternate(control);
            let mut model = AppearanceModel::new(Settings::default());
            let changed = model
                .set(&id, value.clone())
                .unwrap_or_else(|e| panic!("{id} rejected {value:?}: {e}"));
            if id == "desktop.layout"
                && matches!(&value, Value::Choice(c) if c.as_str() == CUSTOM_LAYOUT)
            {
                // Choosing Custom keeps the values; it is a label, not an action.
                assert!(!changed);
                continue;
            }
            assert!(changed, "{id} changed nothing");
            assert_ne!(
                model.settings(),
                base.settings(),
                "{id} did not reach the settings"
            );
        }
    }

    fn alternate(control: &Control) -> Value {
        match control {
            Control::Toggle { value, .. } => Value::Toggle(!value),
            Control::Number {
                value, min, max, ..
            } => {
                let next = if *value + 1.0 <= *max {
                    value + 1.0
                } else {
                    *min
                };
                Value::Number(next)
            }
            Control::Choice {
                options, selected, ..
            } => {
                let next = options
                    .iter()
                    .find(|o| &o.id != selected)
                    .map(|o| o.id.clone())
                    .expect("at least two options");
                Value::Choice(next)
            }
            Control::Text { id, .. } => {
                if id == "accent.custom" {
                    Value::Text("#EF6262".into())
                } else if id == "glass.tint" {
                    Value::Text("#203040".into())
                } else {
                    Value::Text("Noto Sans".into())
                }
            }
        }
    }

    #[test]
    fn theme_controls_reach_the_theme_tokens() {
        let mut model = AppearanceModel::new(Settings::default());
        let dark = model.settings().theme(true);

        model
            .set("theme.mode", Value::Choice("light".into()))
            .unwrap();
        let light = model.settings().theme(false);
        assert_eq!(light.mode, system_theme::ResolvedMode::Light);

        model
            .set("accent.preset", Value::Choice("mint".into()))
            .unwrap();
        assert_eq!(
            model.settings().appearance.accent,
            Rgba::rgb(0x35, 0xC9, 0x8A)
        );

        model
            .set("accent.custom", Value::Text("#123456".into()))
            .unwrap();
        assert_eq!(
            model.settings().appearance.accent,
            Rgba::rgb(0x12, 0x34, 0x56)
        );

        model
            .set("glass.preset", Value::Choice("frosted".into()))
            .unwrap();
        let frosted = GlassPreset::Frosted.params();
        assert_eq!(model.settings().appearance.glass, frosted.clamped());
        assert!(!model.settings().appearance.custom_glass);

        model.set("glass.blur", Value::Number(12.0)).unwrap();
        assert_eq!(model.settings().appearance.glass.blur_radius, 12.0);
        assert!(model.settings().appearance.custom_glass);

        // The theme the desktop draws with changed with the settings.
        let after = model.settings().theme(false);
        assert_ne!(dark.palette.accent, after.palette.accent);
    }

    #[test]
    fn a_bad_value_is_rejected_and_changes_nothing() {
        let mut model = AppearanceModel::new(Settings::default());
        let before = model.settings().clone();
        assert!(model
            .set("accent.custom", Value::Text("not a colour".into()))
            .is_err());
        assert!(model
            .set("theme.mode", Value::Choice("sepia".into()))
            .is_err());
        assert!(model.set("no.such.control", Value::Toggle(true)).is_err());
        assert_eq!(model.settings(), &before);
    }

    #[test]
    fn numbers_are_clamped_to_their_range() {
        let mut model = AppearanceModel::new(Settings::default());
        model.set("panel.size", Value::Number(900.0)).unwrap();
        assert_eq!(model.settings().desktop.panel.size, 72.0);
        // The control shows the clamped value, not the value that was typed.
        match model.control("panel.size") {
            Some(Control::Number { value, .. }) => assert_eq!(*value, 72.0),
            other => panic!("expected a number control, got {other:?}"),
        }
    }

    #[test]
    fn every_layout_preset_is_compatible_and_reported_back() {
        let mut model = AppearanceModel::new(Settings::default());
        assert_eq!(model.layout_preset(), Some(LayoutPreset::DefaultGaming));
        for preset in LayoutPreset::ALL {
            model
                .set("desktop.layout", Value::Choice(preset.id().into()))
                .unwrap();
            assert_eq!(model.layout_preset(), Some(preset), "{}", preset.id());
            match model.control("desktop.layout") {
                Some(Control::Choice { selected, .. }) => {
                    assert_eq!(selected, preset.id());
                }
                other => panic!("expected a choice control, got {other:?}"),
            }
        }
        // An edited value matches no preset, so the row says Custom.
        let mut model = AppearanceModel::new(Settings::default());
        model.set("panel.size", Value::Number(63.0)).unwrap();
        assert_eq!(model.layout_preset(), None);
        match model.control("desktop.layout") {
            Some(Control::Choice { selected, .. }) => assert_eq!(selected, CUSTOM_LAYOUT),
            other => panic!("expected a choice control, got {other:?}"),
        }
    }

    #[test]
    fn motion_controls_follow_the_motion_policy() {
        let mut model = AppearanceModel::new(Settings::default());
        model.set("motion.reduced", Value::Toggle(true)).unwrap();
        assert!(model.settings().motion.reduced_motion);
        // Reduced motion wins over every category, including Window.
        assert!(!model.settings().motion.allows(MotionCategory::Window));
        model.set("motion.reduced", Value::Toggle(false)).unwrap();
        model
            .set("motion.category.dock", Value::Toggle(false))
            .unwrap();
        assert!(!model.settings().motion.allows(MotionCategory::Dock));
        assert!(model.settings().motion.allows(MotionCategory::Window));
        model
            .set("motion.category.dock", Value::Toggle(true))
            .unwrap();
        assert!(model.settings().motion.allows(MotionCategory::Dock));
        model
            .set("a11y.reduce_transparency", Value::Toggle(true))
            .unwrap();
        assert_eq!(model.settings().theme(true).glass.blur_radius, 0.0);
    }

    #[test]
    fn settings_are_saved_and_reloaded_through_the_shared_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("settings.toml"));
        let mut app = AppearanceApp::open(store.clone());
        assert_eq!(app.model().settings(), &Settings::default());

        assert!(app
            .set("accent.preset", Value::Choice("violet".into()))
            .unwrap());
        assert!(store.path().exists());
        let reloaded = store.load().unwrap();
        assert_eq!(reloaded.appearance.accent, Rgba::rgb(0xA0, 0x6B, 0xFF));
        assert_eq!(app.status(), "");
    }

    #[test]
    fn a_corrupt_settings_file_does_not_crash_the_application() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "this is [ not toml").unwrap();
        let store = SettingsStore::new(&path);
        let mut app = AppearanceApp::open(store);
        assert_eq!(app.model().settings(), &Settings::default());
        assert!(app
            .set("theme.mode", Value::Choice("light".into()))
            .unwrap());
        // The bad file is replaced by a valid one.
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("schema_version"));
    }

    #[test]
    fn a_setting_that_is_already_set_is_not_saved_again() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("settings.toml"));
        let mut app = AppearanceApp::open(store.clone());
        assert!(app.set("dock.visible", Value::Toggle(false)).unwrap());
        let first = fs::read_to_string(store.path()).unwrap();
        assert!(!app.set("dock.visible", Value::Toggle(false)).unwrap());
        let second = fs::read_to_string(store.path()).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn an_unwritable_path_reports_an_error_instead_of_panicking() {
        let dir = tempfile::tempdir().unwrap();
        // A directory where the file should be makes the write fail.
        let path = dir.path().join("settings.toml");
        fs::create_dir_all(&path).unwrap();
        let mut app = AppearanceApp::open(SettingsStore::new(&path));
        let error = app
            .set("dock.visible", Value::Toggle(false))
            .expect_err("the save must fail");
        assert!(error.contains("not saved"));
        assert!(app.status().contains("not saved"));
    }
}
