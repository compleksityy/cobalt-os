//! Shared design tokens for Cobalt OS.
//!
//! Every application reads colours, type and glass parameters from this crate.
//! Applications must not hardcode colours. A token set is a [`Theme`].

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// An 8-bit sRGB colour with an 8-bit alpha channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// Errors from parsing a colour token.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TokenError {
    #[error("colour must start with '#': {0}")]
    MissingHash(String),
    #[error("colour must have 3, 6 or 8 hex digits: {0}")]
    BadLength(String),
    #[error("colour has a non-hex digit: {0}")]
    BadDigit(String),
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    // The name matches `tiny_skia::Color::rgba` and the CSS convention; callers
    // read it as a colour literal, so the shared name is deliberate.
    #[allow(clippy::self_named_constructors)]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Parse `#RGB`, `#RRGGBB` or `#RRGGBBAA`.
    pub fn from_hex(input: &str) -> Result<Self, TokenError> {
        let s = input.trim();
        let body = s
            .strip_prefix('#')
            .ok_or_else(|| TokenError::MissingHash(s.to_string()))?;
        if !matches!(body.len(), 3 | 6 | 8) {
            return Err(TokenError::BadLength(s.to_string()));
        }
        if !body.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(TokenError::BadDigit(s.to_string()));
        }
        let nibble = |i: usize| -> u8 {
            u8::from_str_radix(&body[i..i + 1], 16).expect("validated hex digit")
        };
        if body.len() == 3 {
            return Ok(Self::rgb(nibble(0) * 17, nibble(1) * 17, nibble(2) * 17));
        }
        let byte = |i: usize| -> u8 {
            u8::from_str_radix(&body[i..i + 2], 16).expect("validated hex digit")
        };
        Ok(Self {
            r: byte(0),
            g: byte(2),
            b: byte(4),
            a: if body.len() == 8 { byte(6) } else { 255 },
        })
    }

    /// Format as `#RRGGBB`, or `#RRGGBBAA` when not fully opaque.
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn alpha_f32(self) -> f32 {
        f32::from(self.a) / 255.0
    }

    pub fn channels_f32(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            self.alpha_f32(),
        ]
    }

    /// Linear interpolation in sRGB space. `t` is clamped to 0.0..=1.0.
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| -> u8 {
            (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8
        };
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }

    /// Relative luminance as defined by WCAG 2.2.
    pub fn relative_luminance(self) -> f32 {
        fn channel(c: u8) -> f32 {
            let s = f32::from(c) / 255.0;
            if s <= 0.040_45 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// WCAG contrast ratio between two colours, from 1.0 to 21.0.
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let (a, b) = (self.relative_luminance(), other.relative_luminance());
        let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct HexVisitor;
        impl Visitor<'_> for HexVisitor {
            type Value = Rgba;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a hex colour such as \"#3585FF\"")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Rgba, E> {
                Rgba::from_hex(v).map_err(E::custom)
            }
        }
        d.deserialize_str(HexVisitor)
    }
}

/// Light or dark appearance.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
    /// Follow the session preference.
    Auto,
}

impl ThemeMode {
    pub fn resolve(self, session_prefers_dark: bool) -> ResolvedMode {
        match self {
            ThemeMode::Light => ResolvedMode::Light,
            ThemeMode::Dark => ResolvedMode::Dark,
            ThemeMode::Auto => {
                if session_prefers_dark {
                    ResolvedMode::Dark
                } else {
                    ResolvedMode::Light
                }
            }
        }
    }
}

/// A concrete appearance after [`ThemeMode::Auto`] has been resolved.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResolvedMode {
    Light,
    Dark,
}

/// The colour tokens of the design system.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Palette {
    pub background: Rgba,
    pub surface: Rgba,
    pub elevated: Rgba,
    pub accent: Rgba,
    pub accent_secondary: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub error: Rgba,
    pub border: Rgba,
}

impl Palette {
    /// The default dark token set from the product specification.
    pub fn dark() -> Self {
        Self {
            background: Rgba::rgb(0x09, 0x0B, 0x10),
            surface: Rgba::rgb(0x11, 0x17, 0x22),
            elevated: Rgba::rgb(0x19, 0x23, 0x33),
            accent: Rgba::rgb(0x35, 0x85, 0xFF),
            accent_secondary: Rgba::rgb(0x71, 0xA9, 0xFF),
            text: Rgba::rgb(0xF1, 0xF4, 0xFA),
            text_secondary: Rgba::rgb(0x91, 0x9B, 0xAC),
            success: Rgba::rgb(0x35, 0xC9, 0x8A),
            warning: Rgba::rgb(0xF2, 0xB8, 0x4B),
            error: Rgba::rgb(0xEF, 0x62, 0x62),
            border: Rgba::rgb(0xFF, 0xFF, 0xFF),
        }
    }

    /// The default light token set. Accents keep the same hue family.
    pub fn light() -> Self {
        Self {
            background: Rgba::rgb(0xF4, 0xF6, 0xFB),
            surface: Rgba::rgb(0xFF, 0xFF, 0xFF),
            elevated: Rgba::rgb(0xEA, 0xEE, 0xF6),
            accent: Rgba::rgb(0x1F, 0x6F, 0xEB),
            accent_secondary: Rgba::rgb(0x35, 0x85, 0xFF),
            text: Rgba::rgb(0x0E, 0x14, 0x1F),
            text_secondary: Rgba::rgb(0x51, 0x5C, 0x70),
            success: Rgba::rgb(0x1B, 0x8F, 0x5F),
            warning: Rgba::rgb(0xA8, 0x70, 0x12),
            error: Rgba::rgb(0xC4, 0x34, 0x34),
            border: Rgba::rgb(0x00, 0x00, 0x00),
        }
    }

    /// Replace the accent pair with one accent colour and its lighter variant.
    pub fn with_accent(mut self, accent: Rgba, mode: ResolvedMode) -> Self {
        self.accent = accent;
        self.accent_secondary = match mode {
            ResolvedMode::Dark => accent.mix(Rgba::rgb(0xFF, 0xFF, 0xFF), 0.28),
            ResolvedMode::Light => accent.mix(Rgba::rgb(0x00, 0x00, 0x00), 0.22),
        };
        self
    }

    /// A readable foreground colour for text drawn on `background`.
    /// Prefers the main text token, then the secondary one.
    pub fn on(self, background: Rgba) -> Rgba {
        if self.text.contrast_ratio(background) >= 4.5 {
            self.text
        } else {
            self.text_secondary
        }
    }
}

/// Frosted-glass parameters. Values are unit ranges unless stated.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GlassParams {
    /// 0.0 = fully opaque surface, 1.0 = fully transparent glass.
    pub transparency: f32,
    /// Gaussian blur radius in logical pixels.
    pub blur_radius: f32,
    /// Glass tint colour. Its alpha multiplies `transparency`.
    pub tint: Rgba,
    /// 0.0..=1.0 opacity of the hairline border.
    pub border_opacity: f32,
    /// 0.0..=1.0 strength of the top inner highlight.
    pub reflection: f32,
    /// 0.0..=1.0 strength of the drop shadow.
    pub shadow: f32,
    /// Corner radius in logical pixels.
    pub corner_radius: f32,
    /// -0.2..=0.2 lift or drop of the surface luminance.
    pub surface_brightness: f32,
}

impl Default for GlassParams {
    fn default() -> Self {
        Self {
            transparency: 0.42,
            blur_radius: 24.0,
            tint: Rgba::rgba(0x14, 0x1C, 0x2B, 0xE6),
            border_opacity: 0.18,
            reflection: 0.35,
            shadow: 0.45,
            corner_radius: 18.0,
            surface_brightness: 0.0,
        }
    }
}

impl GlassParams {
    /// Clamp every field into its valid range. Invalid input never reaches a renderer.
    pub fn clamped(mut self) -> Self {
        self.transparency = self.transparency.clamp(0.0, 1.0);
        self.blur_radius = self.blur_radius.clamp(0.0, 64.0);
        self.border_opacity = self.border_opacity.clamp(0.0, 1.0);
        self.reflection = self.reflection.clamp(0.0, 1.0);
        self.shadow = self.shadow.clamp(0.0, 1.0);
        self.corner_radius = self.corner_radius.clamp(0.0, 40.0);
        self.surface_brightness = self.surface_brightness.clamp(-0.2, 0.2);
        self
    }

    /// Remove all blur. Used by the reduced-effects and low-performance modes.
    pub fn without_blur(mut self) -> Self {
        self.blur_radius = 0.0;
        self.transparency = self.transparency.min(0.25);
        self
    }

    /// The surface colour after `surface_brightness` is applied.
    pub fn effective_tint(self) -> Rgba {
        let target = if self.surface_brightness >= 0.0 {
            Rgba::rgb(0xFF, 0xFF, 0xFF)
        } else {
            Rgba::rgb(0x00, 0x00, 0x00)
        };
        self.tint.mix(target, self.surface_brightness.abs())
    }
}

/// Named glass presets. Every preset is editable after selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GlassPreset {
    Default,
    Clear,
    Frosted,
    Dark,
    Blue,
    Minimal,
}

impl GlassPreset {
    pub const ALL: [GlassPreset; 6] = [
        GlassPreset::Default,
        GlassPreset::Clear,
        GlassPreset::Frosted,
        GlassPreset::Dark,
        GlassPreset::Blue,
        GlassPreset::Minimal,
    ];

    pub fn id(self) -> &'static str {
        match self {
            GlassPreset::Default => "default",
            GlassPreset::Clear => "clear",
            GlassPreset::Frosted => "frosted",
            GlassPreset::Dark => "dark",
            GlassPreset::Blue => "blue",
            GlassPreset::Minimal => "minimal",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GlassPreset::Default => "Default",
            GlassPreset::Clear => "Clear",
            GlassPreset::Frosted => "Frosted",
            GlassPreset::Dark => "Dark",
            GlassPreset::Blue => "Blue",
            GlassPreset::Minimal => "Minimal",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Preset parameters for a concrete mode.
    ///
    /// A dark glass tint over a light wallpaper looks like dirt, so light mode
    /// uses a white tint, no negative brightness and a softer shadow.
    pub fn params_in(self, mode: ResolvedMode) -> GlassParams {
        let mut p = self.params();
        if mode == ResolvedMode::Light {
            p.tint = Rgba::rgba(0xFF, 0xFF, 0xFF, p.tint.a);
            p.surface_brightness = p.surface_brightness.max(0.0);
            p.shadow *= 0.5;
            p.reflection *= 0.6;
            p.border_opacity = (p.border_opacity * 1.4).min(0.35);
        }
        p.clamped()
    }

    pub fn params(self) -> GlassParams {
        let base = GlassParams::default();
        match self {
            GlassPreset::Default => base,
            GlassPreset::Clear => GlassParams {
                transparency: 0.72,
                blur_radius: 12.0,
                tint: Rgba::rgba(0x1A, 0x22, 0x30, 0xB0),
                border_opacity: 0.12,
                reflection: 0.2,
                shadow: 0.28,
                corner_radius: 16.0,
                surface_brightness: 0.03,
            },
            GlassPreset::Frosted => GlassParams {
                transparency: 0.5,
                blur_radius: 40.0,
                tint: Rgba::rgba(0x16, 0x1F, 0x2F, 0xF0),
                border_opacity: 0.24,
                reflection: 0.5,
                shadow: 0.5,
                corner_radius: 22.0,
                surface_brightness: 0.02,
            },
            GlassPreset::Dark => GlassParams {
                transparency: 0.28,
                blur_radius: 20.0,
                tint: Rgba::rgba(0x08, 0x0B, 0x12, 0xFA),
                border_opacity: 0.1,
                reflection: 0.18,
                shadow: 0.6,
                corner_radius: 14.0,
                surface_brightness: -0.08,
            },
            GlassPreset::Blue => GlassParams {
                transparency: 0.46,
                blur_radius: 28.0,
                tint: Rgba::rgba(0x10, 0x25, 0x4A, 0xE6),
                border_opacity: 0.26,
                reflection: 0.4,
                shadow: 0.42,
                corner_radius: 20.0,
                surface_brightness: 0.05,
            },
            GlassPreset::Minimal => GlassParams {
                transparency: 0.14,
                blur_radius: 0.0,
                tint: Rgba::rgba(0x11, 0x17, 0x22, 0xFF),
                border_opacity: 0.14,
                reflection: 0.0,
                shadow: 0.12,
                corner_radius: 10.0,
                surface_brightness: 0.0,
            },
        }
        .clamped()
    }
}

/// Type tokens.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Typography {
    pub ui_family: String,
    pub mono_family: String,
    /// Base size in logical pixels.
    pub base_size: f32,
    /// Text scaling multiplier, 1.0 = 100 %.
    pub scale: f32,
    /// CSS-style weight, 100..=900.
    pub weight: u16,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            ui_family: "Geist".to_string(),
            mono_family: "Geist Mono".to_string(),
            base_size: 14.0,
            scale: 1.0,
            weight: 400,
        }
    }
}

impl Typography {
    pub fn clamped(mut self) -> Self {
        self.base_size = self.base_size.clamp(9.0, 24.0);
        self.scale = self.scale.clamp(0.75, 2.0);
        self.weight = self.weight.clamp(100, 900);
        self
    }

    /// A concrete pixel size for a scale step such as `-1`, `0`, `1`.
    pub fn size(&self, step: i8) -> f32 {
        let factor = 1.0 + f32::from(step) * 0.125;
        (self.base_size * factor * self.scale).round()
    }
}

/// A complete token set: colours, glass and type.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub mode: ResolvedMode,
    pub palette: Palette,
    pub glass: GlassParams,
    pub typography: Typography,
    /// Corner radius token for application surfaces.
    pub radius: f32,
    /// Spacing unit in logical pixels; all spacing is a multiple of this.
    pub spacing: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

impl Theme {
    pub fn dark() -> Self {
        Self::build(
            ResolvedMode::Dark,
            Palette::dark().accent,
            GlassPreset::Default,
        )
    }

    pub fn light() -> Self {
        Self::build(
            ResolvedMode::Light,
            Palette::light().accent,
            GlassPreset::Default,
        )
    }

    /// Build a theme from a mode, an accent colour and a glass preset.
    pub fn build(mode: ResolvedMode, accent: Rgba, preset: GlassPreset) -> Self {
        let base = match mode {
            ResolvedMode::Dark => Palette::dark(),
            ResolvedMode::Light => Palette::light(),
        };
        Self {
            name: "Cobalt".to_string(),
            mode,
            palette: base.with_accent(accent, mode),
            glass: preset.params_in(mode),
            typography: Typography::default(),
            radius: 16.0,
            spacing: 8.0,
        }
    }

    /// Resolve a requested mode against the session preference and build a theme.
    pub fn from_preferences(
        requested: ThemeMode,
        accent: Rgba,
        preset: GlassPreset,
        session_prefers_dark: bool,
    ) -> Self {
        Self::build(requested.resolve(session_prefers_dark), accent, preset)
    }

    /// Turn off every non-essential visual effect.
    pub fn reduced_effects(&mut self) {
        self.glass = self.glass.without_blur();
        self.glass.reflection = 0.0;
        self.glass.shadow = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let c = Rgba::from_hex("#3585FF").unwrap();
        assert_eq!((c.r, c.g, c.b, c.a), (0x35, 0x85, 0xFF, 255));
        assert_eq!(c.to_hex(), "#3585FF");
    }

    #[test]
    fn hex_short_and_alpha_forms() {
        assert_eq!(Rgba::from_hex("#0af").unwrap(), Rgba::rgb(0x00, 0xAA, 0xFF));
        assert_eq!(
            Rgba::from_hex("#3585FF80").unwrap(),
            Rgba::rgba(0x35, 0x85, 0xFF, 0x80)
        );
        assert_eq!(Rgba::rgba(1, 2, 3, 0x80).to_hex(), "#01020380");
    }

    #[test]
    fn hex_rejects_bad_input() {
        assert!(matches!(
            Rgba::from_hex("3585FF"),
            Err(TokenError::MissingHash(_))
        ));
        assert!(matches!(
            Rgba::from_hex("#3585F"),
            Err(TokenError::BadLength(_))
        ));
        assert!(matches!(
            Rgba::from_hex("#35ZZFF"),
            Err(TokenError::BadDigit(_))
        ));
    }

    #[test]
    fn default_palette_meets_wcag_aa_for_body_text() {
        for palette in [Palette::dark(), Palette::light()] {
            assert!(
                palette.text.contrast_ratio(palette.background) >= 7.0,
                "text contrast too low: {}",
                palette.text.contrast_ratio(palette.background)
            );
            assert!(
                palette.text_secondary.contrast_ratio(palette.surface) >= 4.5,
                "secondary text contrast too low: {}",
                palette.text_secondary.contrast_ratio(palette.surface)
            );
        }
    }

    #[test]
    fn accent_replacement_keeps_readable_text() {
        let accent = Rgba::from_hex("#35C98A").unwrap();
        let theme = Theme::build(ResolvedMode::Dark, accent, GlassPreset::Default);
        assert_eq!(theme.palette.accent, accent);
        assert_ne!(theme.palette.accent_secondary, accent);
        assert!(theme.palette.text.contrast_ratio(theme.palette.background) >= 7.0);
    }

    #[test]
    fn auto_mode_follows_session() {
        assert_eq!(ThemeMode::Auto.resolve(true), ResolvedMode::Dark);
        assert_eq!(ThemeMode::Auto.resolve(false), ResolvedMode::Light);
        assert_eq!(ThemeMode::Light.resolve(true), ResolvedMode::Light);
    }

    #[test]
    fn presets_are_unique_and_clamped() {
        let mut ids: Vec<&str> = GlassPreset::ALL.iter().map(|p| p.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), GlassPreset::ALL.len());
        for preset in GlassPreset::ALL {
            let p = preset.params();
            assert_eq!(p.clamped(), p);
            assert!(p.blur_radius <= 64.0 && p.transparency <= 1.0);
        }
    }

    #[test]
    fn clamped_rejects_out_of_range_input() {
        let p = GlassParams {
            transparency: 5.0,
            blur_radius: -3.0,
            ..GlassParams::default()
        }
        .clamped();
        assert_eq!(p.transparency, 1.0);
        assert_eq!(p.blur_radius, 0.0);
    }

    #[test]
    fn light_mode_uses_a_light_glass_tint() {
        let light = Theme::light();
        let dark = Theme::dark();
        assert!(
            light.glass.tint.relative_luminance() > 0.7,
            "light glass tint must be light"
        );
        assert!(
            dark.glass.tint.relative_luminance() < 0.2,
            "dark glass tint must be dark"
        );
        // Body text must stay readable on the light surface colour.
        assert!(light.palette.text.contrast_ratio(light.glass.tint) >= 4.5);
    }

    #[test]
    fn reduced_effects_remove_blur() {
        let mut theme = Theme::dark();
        theme.reduced_effects();
        assert_eq!(theme.glass.blur_radius, 0.0);
        assert_eq!(theme.glass.shadow, 0.0);
    }

    #[test]
    fn colour_serialises_as_hex_string() {
        #[derive(Serialize, Deserialize)]
        struct Holder {
            accent: Rgba,
        }
        let json = serde_json::to_string(&Holder {
            accent: Rgba::rgb(0x35, 0x85, 0xFF),
        })
        .unwrap();
        assert_eq!(json, r##"{"accent":"#3585FF"}"##);
        let back: Holder = serde_json::from_str(&json).unwrap();
        assert_eq!(back.accent, Rgba::rgb(0x35, 0x85, 0xFF));
    }

    #[test]
    fn type_scale_grows_with_step_and_scale() {
        let t = Typography::default();
        assert!(t.size(1) > t.size(0));
        let mut big = t.clone();
        big.scale = 1.5;
        assert!(big.size(0) > t.size(0));
    }
}
