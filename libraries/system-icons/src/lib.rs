//! The Lucide icon set for Cobalt OS.
//!
//! The SVG files are the official Lucide assets, stored unmodified in
//! `assets/icons/lucide`. Lucide is licensed under the ISC licence; see
//! `assets/icons/lucide/LICENSE`.
//!
//! Icons are embedded in the binary so the desktop works offline.

use std::fmt::Write as _;
use system_theme::Rgba;
use tiny_skia::Pixmap;

/// One embedded icon.
pub struct Icon {
    pub name: &'static str,
    pub svg: &'static str,
}

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        /// Every icon this build ships. Names match the Lucide file names.
        pub const ICONS: &[Icon] = &[
            $(Icon {
                name: $name,
                svg: include_str!(concat!("../../../assets/icons/lucide/", $name, ".svg")),
            }),*
        ];
    };
}

icons![
    "app-window",
    "audio-lines",
    "bell",
    "bluetooth",
    "calendar",
    "clock",
    "cpu",
    "download",
    "files",
    "gamepad-2",
    "hard-drive",
    "image",
    "layers",
    "memory-stick",
    "monitor",
    "palette",
    "power",
    "search",
    "settings",
    "shield-check",
    "terminal",
    "volume-2",
    "wifi",
];

/// The raw SVG source of an embedded icon.
pub fn svg(name: &str) -> Option<&'static str> {
    ICONS.iter().find(|i| i.name == name).map(|i| i.svg)
}

/// True when this build embeds the named icon.
pub fn has(name: &str) -> bool {
    svg(name).is_some()
}

/// Every icon name, sorted.
pub fn names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = ICONS.iter().map(|i| i.name).collect();
    v.sort_unstable();
    v
}

/// Replace `currentColor` so resvg draws the icon in `color`.
fn tinted_svg(source: &str, color: Rgba) -> String {
    let mut hex = String::with_capacity(7);
    let _ = write!(hex, "#{:02X}{:02X}{:02X}", color.r, color.g, color.b);
    source.replace("currentColor", &hex)
}

/// Rasterise an icon into a `size` x `size` pixmap. Antialiased, premultiplied.
pub fn render(name: &str, size: u32, color: Rgba) -> Option<Pixmap> {
    if size == 0 {
        return None;
    }
    let source = tinted_svg(svg(name)?, color);
    let options = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(&source, &options).ok()?;
    let mut pixmap = Pixmap::new(size, size)?;
    let target = tree.size().width().max(1.0);
    let scale = size as f32 / target;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // Alpha is applied by the caller when it composites the pixmap, so the
    // icon keeps full antialiasing and is not blended twice.
    Some(pixmap)
}

/// The icon that represents an application in the dock and launcher.
///
/// Applications without a dedicated asset use their functional icon, not a
/// branded glyph. A later release can read the icon from the desktop entry.
pub fn app_icon(app_id: &str) -> &'static str {
    let exact = match app_id {
        "org.cmplx.Files" => "files",
        "org.cmplx.Terminal" => "terminal",
        "org.cmplx.Settings" => "settings",
        "org.cmplx.Software" => "download",
        "org.cmplx.Updates" => "layers",
        "org.cmplx.Hardware" => "cpu",
        "org.cmplx.Gaming" => "gamepad-2",
        "org.cmplx.Appearance" => "palette",
        "org.cmplx.Welcome" => "app-window",
        "org.cmplx.TextEditor" => "files",
        "org.cmplx.ImageViewer" => "image",
        "org.cmplx.SystemMonitor" => "monitor",
        "org.cmplx.Calendar" => "calendar",
        "org.cmplx.Clock" => "clock",
        "org.cmplx.Archive" => "hard-drive",
        "org.cmplx.Screenshot" => "image",
        "ai.storyteller.artcraft-launcher" => "palette",
        "ai.storyteller.photocraft" => "image",
        "com.valvesoftware.Steam" => "gamepad-2",
        _ => "",
    };
    if !exact.is_empty() {
        return exact;
    }
    // A third-party application keeps its own reverse-DNS id. The last part of
    // the id usually names the application, so the dock shows the right icon for
    // `org.example.Terminal` without a table entry for every publisher.
    let short = app_id.rsplit(['.', '-', '_']).next().unwrap_or(app_id);
    match short.to_ascii_lowercase().as_str() {
        "terminal" | "foot" | "konsole" | "alacritty" | "kitty" => "terminal",
        "files" | "nautilus" | "dolphin" => "files",
        "settings" => "settings",
        "appearance" | "theme" => "palette",
        "software" | "store" => "download",
        "updates" => "layers",
        "hardware" => "cpu",
        "gaming" | "steam" => "gamepad-2",
        "texteditor" | "editor" => "files",
        "imageviewer" | "image" | "photocraft" => "image",
        "systemmonitor" | "monitor" => "monitor",
        "calendar" => "calendar",
        "clock" => "clock",
        "archive" => "hard-drive",
        _ => "app-window",
    }
}

/// Status and settings rows use these icons consistently.
pub fn status_icon(kind: &str) -> &'static str {
    match kind {
        "volume" => "volume-2",
        "network" => "wifi",
        "bluetooth" => "bluetooth",
        "power" => "power",
        "notifications" => "bell",
        "search" => "search",
        "cpu" => "cpu",
        "memory" => "memory-stick",
        "audio" => "audio-lines",
        "security" => "shield-check",
        _ => "app-window",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn third_party_ids_get_a_matching_icon_from_their_last_name() {
        assert_eq!(app_icon("org.cobalt.Terminal"), "terminal");
        assert_eq!(app_icon("org.cobalt.Appearance"), "palette");
        assert_eq!(app_icon("com.example.foot"), "terminal");
        assert_eq!(app_icon("org.cmplx.Terminal"), "terminal");
        assert_eq!(app_icon("com.example.Mystery"), "app-window");
    }

    #[test]
    fn every_embedded_icon_parses_and_renders() {
        for icon in ICONS {
            let pixmap = render(icon.name, 32, Rgba::rgb(0xF1, 0xF4, 0xFA))
                .unwrap_or_else(|| panic!("icon {} did not render", icon.name));
            assert_eq!(pixmap.width(), 32);
            assert!(
                pixmap.pixels().iter().any(|p| p.alpha() > 0),
                "icon {} produced an empty pixmap",
                icon.name
            );
        }
    }

    #[test]
    fn unknown_icon_is_none() {
        assert!(render("does-not-exist", 24, Rgba::rgb(255, 255, 255)).is_none());
        assert!(!has("does-not-exist"));
        assert!(has("settings"));
    }

    #[test]
    fn names_are_sorted_and_unique() {
        let names = names();
        let mut sorted = names.clone();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len());
        assert!(names.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn current_colour_is_replaced() {
        let tinted = tinted_svg(
            r#"<path stroke="currentColor"/>"#,
            Rgba::rgb(0x35, 0x85, 0xFF),
        );
        assert!(!tinted.contains("currentColor"));
        assert!(tinted.contains("#3585FF"));
    }

    #[test]
    fn every_app_icon_exists() {
        for app in [
            "org.cmplx.Files",
            "org.cmplx.Terminal",
            "org.cmplx.Settings",
            "org.cmplx.Gaming",
            "org.cmplx.Software",
            "com.valvesoftware.Steam",
            "ai.storyteller.artcraft-launcher",
            "unknown.application",
        ] {
            assert!(has(app_icon(app)), "{app} maps to a missing icon");
        }
        for kind in ["volume", "network", "bluetooth", "cpu", "memory"] {
            assert!(has(status_icon(kind)));
        }
    }
}
