//! The Cobalt OS shell: panel, dock, launcher and notifications.
//!
//! This crate holds the layout and the drawing. It has no session or window
//! system code, so it can be tested and previewed on any machine.
//!
//! Each component has a `paint_*` function. A full desktop canvas calls all of
//! them. A session host calls one of them on a small canvas whose origin is
//! moved to the surface position, so the same code draws one panel on a
//! Wayland layer surface and the whole desktop in a preview.

use system_config::{Edge, Settings};
use system_core::{format_bytes, Reading};
use system_theme::{Rgba, Theme};
use system_ui::{Canvas, Rect, Weight};

/// The top-level surfaces and the hit regions inside them.
#[derive(Clone, Debug)]
pub struct DesktopLayout {
    pub panel: Rect,
    pub panel_launcher_button: Rect,
    pub panel_clock: Rect,
    pub panel_status: Vec<Rect>,
    pub dock: Rect,
    pub dock_icons: Vec<Rect>,
    pub widget: Rect,
    pub notification: Rect,
    pub launcher: Rect,
}

/// Data the shell shows. Filled by the session, or by the preview binary.
#[derive(Clone, Debug)]
pub struct ShellModel {
    pub clock: String,
    pub date: String,
    pub apps: Vec<AppEntry>,
    pub notifications: Vec<Notification>,
    pub hardware: system_core::HardwareReport,
}

#[derive(Clone, Debug)]
pub struct AppEntry {
    pub app_id: String,
    pub name: String,
    pub category: String,
}

#[derive(Clone, Debug)]
pub struct Notification {
    pub app: String,
    pub title: String,
    pub body: String,
}

impl ShellModel {
    /// The desktop applications this build ships entries for, plus the
    /// third-party applications the product integrates.
    pub fn default_apps() -> Vec<AppEntry> {
        let app = |id: &str, name: &str, category: &str| AppEntry {
            app_id: id.to_string(),
            name: name.to_string(),
            category: category.to_string(),
        };
        vec![
            app("org.cmplx.Files", "Files", "System"),
            app("org.cmplx.Terminal", "Terminal", "System"),
            app("org.cmplx.Settings", "Settings", "System"),
            app("org.cmplx.Appearance", "Appearance", "Personalisation"),
            app("org.cmplx.Software", "Software", "System"),
            app("org.cmplx.Updates", "Updates", "System"),
            app("org.cmplx.Hardware", "Hardware", "System"),
            app("org.cmplx.SystemMonitor", "System Monitor", "System"),
            app("org.cmplx.Gaming", "Gaming", "Gaming"),
            app("org.cmplx.Welcome", "Welcome", "Getting started"),
            app("com.valvesoftware.Steam", "Steam", "Gaming"),
            app(
                "ai.storyteller.artcraft-launcher",
                "ArtCraft Launcher",
                "Creative",
            ),
        ]
    }

    pub fn with_defaults(clock: String, date: String) -> Self {
        Self {
            clock,
            date,
            apps: Self::default_apps(),
            notifications: vec![Notification {
                app: "Updates".into(),
                title: "System is up to date".into(),
                body: "Cobalt OS 0.2 (development). No restart is needed.".into(),
            }],
            hardware: system_core::collect(),
        }
    }
}

/// The applications the dock shows, in pinned order.
///
/// A pinned id with no installed application is left out, so the dock and its
/// click regions always agree on which icon is where.
pub fn pinned_apps<'a>(settings: &Settings, model: &'a ShellModel) -> Vec<&'a AppEntry> {
    let pinned: Vec<&AppEntry> = settings
        .desktop
        .dock
        .pinned
        .iter()
        .filter_map(|id| model.apps.iter().find(|a| &a.app_id == id))
        .collect();
    if !pinned.is_empty() {
        return pinned;
    }
    // Nothing on the pinned list is installed: a fresh image, or a pin to an
    // application that was removed. Fall back to the first installed
    // applications so the dock is never an empty card.
    model.apps.iter().take(DOCK_FALLBACK).collect()
}

/// How many applications the dock shows when no pin is installed.
pub const DOCK_FALLBACK: usize = 4;

/// Default dock height and spacing from the settings, in logical pixels.
pub fn layout(width: f32, height: f32, settings: &Settings, model: &ShellModel) -> DesktopLayout {
    let panel_size = settings.desktop.panel.size;
    let panel = match settings.desktop.panel.position {
        Edge::Top => Rect::new(0.0, 0.0, width, panel_size),
        Edge::Bottom => Rect::new(0.0, height - panel_size, width, panel_size),
        Edge::Left => Rect::new(0.0, 0.0, panel_size, height),
        Edge::Right => Rect::new(width - panel_size, 0.0, panel_size, height),
    };

    let item = 20.0;
    let pad = 12.0;
    let panel_launcher_button = Rect::new(panel.x + pad, panel.center_y() - item / 2.0, 90.0, item);
    let panel_clock = Rect::new(panel.center_x() - 60.0, panel.center_y() - 9.0, 120.0, 18.0);
    let mut panel_status = Vec::new();
    for i in 0..4 {
        panel_status.push(Rect::new(
            panel.right() - pad - item - i as f32 * (item + 10.0),
            panel.center_y() - item / 2.0,
            item,
            item,
        ));
    }

    let icon_size = settings.desktop.dock.icon_size;
    let spacing = settings.desktop.dock.spacing;
    let dock_h = settings.desktop.dock.size;
    let pinned = pinned_apps(settings, model);
    let count = pinned.len().max(1) as f32;
    let dock_w = count * icon_size + (count - 1.0) * spacing + 28.0;
    let margin = 16.0;
    let dock = if settings.desktop.dock.visible {
        match settings.desktop.dock.position {
            Edge::Bottom => Rect::new(
                width / 2.0 - dock_w / 2.0,
                height - dock_h - margin,
                dock_w,
                dock_h,
            ),
            Edge::Top => Rect::new(width / 2.0 - dock_w / 2.0, margin, dock_w, dock_h),
            Edge::Left => Rect::new(margin, height / 2.0 - dock_w / 2.0, dock_h, dock_w),
            Edge::Right => Rect::new(
                width - dock_h - margin,
                height / 2.0 - dock_w / 2.0,
                dock_h,
                dock_w,
            ),
        }
    } else {
        Rect::new(0.0, 0.0, 0.0, 0.0)
    };

    let mut dock_icons = Vec::new();
    if settings.desktop.dock.visible {
        for i in 0..pinned.len() {
            dock_icons.push(Rect::new(
                dock.x + 14.0 + i as f32 * (icon_size + spacing),
                dock.center_y() - icon_size / 2.0,
                icon_size,
                icon_size,
            ));
        }
    }

    // Widgets sit below a top panel, but beside a vertical panel.
    let top_inset = if settings.desktop.panel.position == Edge::Top {
        panel_size
    } else {
        0.0
    };
    // Desktop widgets and notification cards need room. The session hides the
    // widget and moves the notification above the dock on small screens.
    let widget = if width >= 1024.0 && height >= 700.0 {
        Rect::new(width - 332.0, top_inset + 24.0, 300.0, 190.0)
    } else {
        Rect::new(0.0, 0.0, 0.0, 0.0)
    };
    let notification = if width >= 900.0 {
        let y = (height - 150.0).min(dock.y - 116.0).max(0.0);
        Rect::new(width - 392.0, y, 360.0, 96.0)
    } else {
        Rect::new(0.0, 0.0, 0.0, 0.0)
    };
    let launcher_w = 760.0_f32.min(width - 80.0);
    let launcher_h = 520.0_f32.min(height - 120.0);
    let launcher = Rect::new(
        width / 2.0 - launcher_w / 2.0,
        height / 2.0 - launcher_h / 2.0,
        launcher_w,
        launcher_h,
    );

    DesktopLayout {
        panel,
        panel_launcher_button,
        panel_clock,
        panel_status,
        dock,
        dock_icons,
        widget,
        notification,
        launcher,
    }
}

/// Draw the desktop backdrop across `screen`: a dark gradient with two soft
/// accent glows.
///
/// The canvas origin decides which part of that backdrop lands on the canvas, so
/// a panel surface gets the same pixels that sit under it on the full desktop.
pub fn paint_wallpaper_region(canvas: &mut Canvas, theme: &Theme, screen: (f32, f32)) {
    paint_wallpaper_region_blur(canvas, theme, screen, true);
}

/// As [`paint_wallpaper_region`], but the blur can be skipped.
///
/// When the user turns transparency off, the glass is opaque and the blurred
/// backdrop is never visible, so the 90 px blur is pure cost. The gradient and
/// the glow stay, because they are what the glass sits on.
pub fn paint_wallpaper_region_blur(
    canvas: &mut Canvas,
    theme: &Theme,
    screen: (f32, f32),
    blur: bool,
) {
    let p = &theme.palette;
    let (w, h) = (screen.0.max(1.0), screen.1.max(1.0));
    canvas.fill_vertical_in(
        Rect::new(0.0, 0.0, w, h),
        p.background,
        p.background.mix(p.surface, 0.55),
    );
    canvas.fill_circle(w * 0.2, h * 0.28, h * 0.42, p.accent.with_alpha(46));
    canvas.fill_circle(
        w * 0.78,
        h * 0.72,
        h * 0.38,
        p.accent_secondary.with_alpha(34),
    );
    canvas.fill_circle(w * 0.62, h * 0.15, h * 0.22, p.accent.with_alpha(22));
    if blur {
        canvas.blur_rect(Rect::new(0.0, 0.0, w, h), 90.0);
    }
}

/// Draw the wallpaper for a canvas that covers the whole screen.
pub fn paint_wallpaper(canvas: &mut Canvas, theme: &Theme) {
    let screen = (canvas.width() as f32, canvas.height() as f32);
    paint_wallpaper_region(canvas, theme, screen);
}

/// What the pointer is over. The panel, the dock and the launcher draw a
/// highlight for the hovered item.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hover {
    pub panel_launcher: bool,
    pub panel_status: Option<usize>,
    pub dock_icon: Option<usize>,
    pub notification: bool,
    pub launcher_tile: Option<usize>,
    pub launcher_search: bool,
}

/// What the launcher shows: opening progress, the typed query and the selected
/// and hovered tiles.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LauncherView<'a> {
    pub progress: f32,
    pub query: &'a str,
    pub selected: Option<usize>,
    pub hover_tile: Option<usize>,
    pub hover_search: bool,
}

impl Default for LauncherView<'_> {
    fn default() -> Self {
        Self {
            progress: 1.0,
            query: "",
            selected: None,
            hover_tile: None,
            hover_search: false,
        }
    }
}

/// The system card: measured hardware readings only.
pub fn paint_widget(
    canvas: &mut Canvas,
    theme: &Theme,
    settings: &Settings,
    model: &ShellModel,
    l: &DesktopLayout,
) {
    let p = &theme.palette;
    let body = theme.typography.size(0);
    let small = theme.typography.size(-1);
    let _ = settings;
    if l.widget.w <= 0.0 {
        return;
    }
    // Only measured readings are listed. A value the kernel does not provide is
    // left out rather than guessed, and the footer says why the card is short.
    canvas.glass(l.widget, theme);
    canvas.text(
        "System",
        l.widget.x + 18.0,
        l.widget.y + 18.0,
        body,
        p.text,
        Weight::Medium,
    );
    let report = &model.hardware;
    let mut rows: Vec<(&str, String)> = vec![(
        "CPU",
        format!("{} logical cores", report.cpu.logical_cores.max(1)),
    )];
    if !report.os_name.is_empty() {
        rows.push(("System", report.os_name.clone()));
    }
    if report.memory.total_kib > 0 {
        rows.push((
            "Memory",
            format!(
                "{} of {}",
                format_bytes(report.memory.used_kib() * 1024),
                format_bytes(report.memory.total_kib * 1024)
            ),
        ));
    }
    if let Some(gpu) = report.gpus.first() {
        let driver = gpu
            .driver
            .value()
            .map(String::as_str)
            .unwrap_or("driver unknown");
        rows.push(("GPU", format!("{} {driver}", gpu.vendor.label())));
        if let Reading::Known { value } = gpu.temperature_c {
            rows.push(("GPU temperature", format!("{value:.0} C")));
        }
    }
    if let Reading::Known { value } = report.cpu.temperature_c {
        rows.push(("CPU temperature", format!("{value:.0} C")));
    }
    if !report.disks.is_empty() {
        rows.push(("Storage", format!("{} devices", report.disks.len())));
    }
    let mut y = l.widget.y + 18.0 + body + 16.0;
    for (label, value) in &rows {
        canvas.text(
            label,
            l.widget.x + 18.0,
            y,
            small,
            p.text_secondary,
            Weight::Regular,
        );
        let vw = canvas.text_width(value, small, Weight::Regular);
        canvas.text(
            value,
            l.widget.right() - 18.0 - vw,
            y,
            small,
            p.text,
            Weight::Regular,
        );
        y += small + 15.0;
    }
    let footer = if cfg!(target_os = "linux") {
        "Measured from /proc and /sys"
    } else {
        "Hardware readings need Linux"
    };
    canvas.text(
        footer,
        l.widget.x + 18.0,
        l.widget.bottom() - small - 16.0,
        theme.typography.size(-2),
        p.text_secondary,
        Weight::Regular,
    );
}

/// Shorten a name to a character count, never a byte count.
///
/// Desktop entries may contain any UTF-8 name. Slicing a string by bytes can
/// land inside a character and panic, so the cut is made on characters.
fn elide(name: &str, max: usize, keep: usize) -> String {
    if name.chars().count() > max {
        let mut short: String = name.chars().take(keep).collect();
        short.push_str("...");
        short
    } else {
        name.to_string()
    }
}

/// The first notification card.
pub fn paint_notification(
    canvas: &mut Canvas,
    theme: &Theme,
    model: &ShellModel,
    l: &DesktopLayout,
) {
    let p = &theme.palette;
    let body = theme.typography.size(0);
    let small = theme.typography.size(-1);
    if l.notification.w <= 0.0 {
        return;
    }
    let Some(n) = model.notifications.first() else {
        return;
    };
    canvas.glass(l.notification, theme);
    let icon = Rect::new(l.notification.x + 18.0, l.notification.y + 20.0, 24.0, 24.0);
    canvas.icon(system_icons::status_icon("notifications"), icon, p.accent);
    let tx = icon.right() + 14.0;
    canvas.text(
        &n.app,
        tx,
        l.notification.y + 18.0,
        small,
        p.text_secondary,
        Weight::Regular,
    );
    canvas.text(
        &n.title,
        tx,
        l.notification.y + 38.0,
        body,
        p.text,
        Weight::Medium,
    );
    canvas.text(
        &n.body,
        tx,
        l.notification.y + 60.0,
        theme.typography.size(-1),
        p.text_secondary,
        Weight::Regular,
    );
}

/// The dock with one tile per pinned application.
pub fn paint_dock(
    canvas: &mut Canvas,
    theme: &Theme,
    settings: &Settings,
    model: &ShellModel,
    l: &DesktopLayout,
    hover: &Hover,
) {
    let p = &theme.palette;
    if !settings.desktop.dock.visible || l.dock.w <= 0.0 {
        return;
    }
    canvas.glass(l.dock, theme);
    for (index, (entry, rect)) in pinned_apps(settings, model)
        .into_iter()
        .zip(l.dock_icons.iter())
        .enumerate()
    {
        let hovered = hover.dock_icon == Some(index);
        let tile = rect.inset(-6.0);
        let fill = if hovered {
            p.elevated.with_alpha(220)
        } else {
            p.elevated.with_alpha(150)
        };
        canvas.fill_rect(tile, fill, theme.radius * 0.6);
        canvas.icon(system_icons::app_icon(&entry.app_id), *rect, p.text);
    }
    // Running indicator for the first pinned application.
    if let Some(first) = l.dock_icons.first() {
        canvas.fill_rect(
            Rect::new(first.center_x() - 8.0, l.dock.bottom() - 9.0, 16.0, 3.0),
            p.accent,
            2.0,
        );
    }
}

/// The panel: launcher button, clock, date and status icons.
pub fn paint_panel(
    canvas: &mut Canvas,
    theme: &Theme,
    settings: &Settings,
    model: &ShellModel,
    l: &DesktopLayout,
    hover: &Hover,
) {
    let p = &theme.palette;
    let small = theme.typography.size(-1);
    // Panels touch the screen edge, so they have square corners.
    canvas.glass_with(l.panel, theme, &theme.glass, 0.0);
    if hover.panel_launcher {
        canvas.fill_rect(
            l.panel_launcher_button.inset(-6.0),
            p.elevated.with_alpha(150),
            theme.radius * 0.6,
        );
    }
    canvas.icon(
        "search",
        Rect::new(
            l.panel_launcher_button.x,
            l.panel_launcher_button.y,
            16.0,
            16.0,
        ),
        p.text_secondary,
    );
    canvas.text(
        "Activities",
        l.panel_launcher_button.x + 24.0,
        l.panel_launcher_button.y + 1.0,
        small,
        p.text,
        Weight::Medium,
    );
    if settings.desktop.panel.show_clock {
        canvas.text_centred(&model.clock, l.panel_clock, small, p.text, Weight::Medium);
        let dw = canvas.text_width(&model.date, small, Weight::Regular);
        canvas.text(
            &model.date,
            l.panel.right() - 240.0 - dw,
            l.panel_clock.y + 1.0,
            small,
            p.text_secondary,
            Weight::Regular,
        );
    }
    if settings.desktop.panel.show_status {
        for (i, rect) in l.panel_status.iter().enumerate() {
            let name = match i {
                0 => "volume-2",
                1 => "wifi",
                2 => "bluetooth",
                _ => "bell",
            };
            let colour = if hover.panel_status == Some(i) {
                p.text
            } else {
                p.text_secondary
            };
            canvas.icon(name, *rect, colour);
        }
    }
}

/// The clickable regions inside the launcher.
///
/// The painter and the session host both read this, so a click lands on the
/// tile that is drawn under the pointer.
#[derive(Clone, Debug, Default)]
pub struct LauncherRegions {
    pub search: Rect,
    pub tiles: Vec<Rect>,
    pub columns: usize,
    pub power: Rect,
}

/// Compute the launcher regions for a layout.
///
/// `app_count` is the number of entries the launcher is showing, which for a
/// search is the number of results, not the number of installed applications.
pub fn launcher_regions(
    theme: &Theme,
    settings: &Settings,
    app_count: usize,
    l: &DesktopLayout,
) -> LauncherRegions {
    let pad = 26.0;
    let small = theme.typography.size(-1);
    let title_size = theme.typography.size(2);
    let search = Rect::new(
        l.launcher.x + pad,
        l.launcher.y + pad + title_size + 14.0,
        l.launcher.w - pad * 2.0,
        42.0,
    );
    let columns = settings.desktop.launcher.grid_columns.max(3) as usize;
    let tile_w = (l.launcher.w - pad * 2.0 - (columns as f32 - 1.0) * 12.0) / columns as f32;
    let tile_h = 88.0;
    let first = search.bottom() + 22.0 + small + 12.0;
    // Leave room for the footer and the power button. A short card (a small
    // screen, or a 2x display with few logical pixels) shows fewer rows instead
    // of drawing tiles over the footer.
    let footer_top = l.launcher.bottom() - pad - 34.0;
    let available = (footer_top - first).max(0.0);
    let rows = (((available + 12.0) / (tile_h + 12.0)).floor() as usize).clamp(1, 3);
    let mut tiles = Vec::new();
    for i in 0..app_count.min(columns * rows) {
        let (col, row) = (i % columns, i / columns);
        tiles.push(Rect::new(
            l.launcher.x + pad + col as f32 * (tile_w + 12.0),
            first + row as f32 * (tile_h + 12.0),
            tile_w,
            tile_h,
        ));
    }
    let power = Rect::new(
        l.launcher.right() - pad - 28.0,
        l.launcher.bottom() - pad - 24.0,
        24.0,
        24.0,
    );
    LauncherRegions {
        search,
        tiles,
        columns,
        power,
    }
}

/// The application launcher card, over a dimmed desktop.
///
/// `progress` is the opening animation, from 0.0 to 1.0. A reduced-motion
/// session passes 1.0 on the first frame.
pub fn paint_launcher(
    canvas: &mut Canvas,
    theme: &Theme,
    settings: &Settings,
    apps: &[AppEntry],
    l: &DesktopLayout,
    view: &LauncherView,
) {
    let p = &theme.palette;
    let w = canvas.width() as f32 + canvas.origin().0.abs();
    let h = canvas.height() as f32 + canvas.origin().1.abs();
    let progress = view.progress.clamp(0.0, 1.0);
    if progress <= 0.0 {
        return;
    }
    canvas.fill_rect(
        Rect::new(0.0, 0.0, w, h),
        Rgba::rgba(0, 0, 0, (120.0 * progress).round() as u8),
        0.0,
    );
    canvas.glass(l.launcher, theme);

    let pad = 26.0;
    let small = theme.typography.size(-1);
    let title_size = theme.typography.size(2);
    let r = launcher_regions(theme, settings, apps.len(), l);

    canvas.text(
        "Applications",
        l.launcher.x + pad,
        l.launcher.y + pad,
        title_size,
        p.text,
        Weight::Medium,
    );

    let search_fill = if view.hover_search {
        p.elevated.with_alpha(230)
    } else {
        p.elevated.with_alpha(190)
    };
    canvas.fill_rect(r.search, search_fill, theme.radius * 0.75);
    canvas.icon(
        "search",
        Rect::new(r.search.x + 14.0, r.search.center_y() - 8.0, 16.0, 16.0),
        p.text_secondary,
    );
    let baseline = r.search.center_y() - small * 0.62;
    if view.query.is_empty() {
        canvas.text(
            "Search applications, settings and files",
            r.search.x + 42.0,
            baseline,
            small,
            p.text_secondary,
            Weight::Regular,
        );
    } else {
        canvas.text(
            view.query,
            r.search.x + 42.0,
            baseline,
            small,
            p.text,
            Weight::Regular,
        );
        // The search field always holds the keyboard while the launcher is open.
        let caret = r.search.x + 42.0 + canvas.text_width(view.query, small, Weight::Regular) + 1.0;
        canvas.fill_rect(Rect::new(caret, baseline, 1.5, small + 2.0), p.accent, 0.0);
    }

    if apps.is_empty() {
        // No application desktop entries were found, or nothing matches the
        // query. Say so instead of drawing tiles that cannot start anything.
        let y = r.search.bottom() + 22.0 + small + 12.0;
        canvas.text(
            "No applications installed",
            l.launcher.x + pad,
            y,
            theme.typography.size(1),
            p.text,
            Weight::Medium,
        );
        canvas.text(
            "Install software with Software, or add a desktop entry to start it here.",
            l.launcher.x + pad,
            y + theme.typography.size(1) + 10.0,
            small,
            p.text_secondary,
            Weight::Regular,
        );
    } else {
        let y = r.search.bottom() + 22.0;
        canvas.text(
            "Pinned",
            l.launcher.x + pad,
            y,
            small,
            p.text_secondary,
            Weight::Medium,
        );
        for (index, (entry, tile)) in apps.iter().zip(r.tiles.iter()).enumerate() {
            let hovered = view.hover_tile == Some(index);
            let fill = if hovered {
                p.elevated.with_alpha(200)
            } else {
                p.elevated.with_alpha(140)
            };
            canvas.fill_rect(*tile, fill, theme.radius);
            if view.selected == Some(index) {
                canvas.stroke_rect(*tile, p.accent, theme.radius, 2.0);
            }
            canvas.icon(
                system_icons::app_icon(&entry.app_id),
                Rect::new(tile.center_x() - 13.0, tile.y + 16.0, 26.0, 26.0),
                p.text,
            );
            let name = elide(&entry.name, 14, 12);
            let nw = canvas.text_width(&name, small, Weight::Regular);
            canvas.text(
                &name,
                tile.center_x() - nw / 2.0,
                tile.y + 52.0,
                small,
                p.text,
                Weight::Regular,
            );
            let cw = canvas.text_width(&entry.category, theme.typography.size(-2), Weight::Regular);
            canvas.text(
                &entry.category,
                tile.center_x() - cw / 2.0,
                tile.y + 68.0,
                theme.typography.size(-2),
                p.text_secondary,
                Weight::Regular,
            );
        }
    }

    // Categories, from the applications on screen.
    let footer = l.launcher.bottom() - pad;
    let mut categories: Vec<&str> = apps.iter().map(|a| a.category.as_str()).collect();
    categories.sort_unstable();
    categories.dedup();
    let cat_y = r
        .tiles
        .last()
        .map_or(r.search.bottom() + 22.0, |t| t.bottom())
        + 26.0;
    // The footer is pinned to the bottom. A small card has no room for the
    // category chips above it, so they are left out rather than overlapped.
    let footer_top = footer - 16.0 - small - 8.0;
    let chips_fit = cat_y + small + 12.0 + 28.0 <= footer_top;
    if !categories.is_empty() && chips_fit {
        canvas.text(
            "Categories",
            l.launcher.x + pad,
            cat_y,
            small,
            p.text_secondary,
            Weight::Medium,
        );
        let mut cx = l.launcher.x + pad;
        for category in &categories {
            let w = canvas.text_width(category, small, Weight::Regular) + 28.0;
            let chip = Rect::new(cx, cat_y + small + 12.0, w, 28.0);
            canvas.fill_rect(chip, p.elevated.with_alpha(150), 14.0);
            canvas.text_centred(
                category,
                chip,
                theme.typography.size(-2),
                p.text,
                Weight::Medium,
            );
            cx += w + 10.0;
        }
    }

    // Footer with the active theme and layout names.
    canvas.text(
        &format!(
            "{} glass  \u{00b7}  {} layout  \u{00b7}  {}",
            settings.appearance.preset,
            settings.desktop.panel.position.id(),
            theme.name
        ),
        l.launcher.x + pad,
        footer - 16.0,
        theme.typography.size(-2),
        p.text_secondary,
        Weight::Regular,
    );
    canvas.icon("power", r.power, p.text_secondary);
}

/// Draw the desktop: wallpaper, widget, notification, dock and panel.
pub fn render_desktop(
    canvas: &mut Canvas,
    theme: &Theme,
    settings: &Settings,
    model: &ShellModel,
) -> DesktopLayout {
    let screen = (canvas.width() as f32, canvas.height() as f32);
    let l = layout(screen.0, screen.1, settings, model);
    paint_wallpaper_region(canvas, theme, screen);
    paint_widget(canvas, theme, settings, model, &l);
    paint_notification(canvas, theme, model, &l);
    paint_dock(canvas, theme, settings, model, &l, &Hover::default());
    paint_panel(canvas, theme, settings, model, &l, &Hover::default());
    l
}

/// Draw the application launcher over a dimmed desktop.
pub fn render_launcher(
    canvas: &mut Canvas,
    theme: &Theme,
    settings: &Settings,
    model: &ShellModel,
) -> DesktopLayout {
    render_launcher_with(canvas, theme, settings, model, 1.0)
}

/// The same, with an opening animation.
pub fn render_launcher_with(
    canvas: &mut Canvas,
    theme: &Theme,
    settings: &Settings,
    model: &ShellModel,
    progress: f32,
) -> DesktopLayout {
    let screen = (canvas.width() as f32, canvas.height() as f32);
    let l = layout(screen.0, screen.1, settings, model);
    paint_wallpaper_region(canvas, theme, screen);
    paint_widget(canvas, theme, settings, model, &l);
    paint_notification(canvas, theme, model, &l);
    paint_dock(canvas, theme, settings, model, &l, &Hover::default());
    paint_panel(canvas, theme, settings, model, &l, &Hover::default());
    let view = LauncherView {
        progress,
        ..LauncherView::default()
    };
    paint_launcher(canvas, theme, settings, &model.apps, &l, &view);
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use system_config::{LayoutPreset, Settings};
    use system_theme::GlassPreset;

    fn model() -> ShellModel {
        ShellModel::with_defaults("21:42".into(), "Mon 8 Dec".into())
    }

    fn inside(outer: Rect, inner: Rect) -> bool {
        inner.x >= outer.x - 0.01
            && inner.y >= outer.y - 0.01
            && inner.right() <= outer.right() + 0.01
            && inner.bottom() <= outer.bottom() + 0.01
    }

    #[test]
    fn layout_stays_inside_the_screen() {
        let s = Settings::default();
        let l = layout(1920.0, 1080.0, &s, &model());
        let screen = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        for r in [l.panel, l.dock, l.widget, l.notification, l.launcher] {
            assert!(inside(screen, r), "surface outside screen: {r:?}");
        }
        for r in &l.dock_icons {
            assert!(inside(l.dock, *r), "dock icon outside dock: {r:?}");
        }
        for r in &l.panel_status {
            assert!(inside(l.panel, *r), "status icon outside panel: {r:?}");
        }
    }

    #[test]
    fn dock_is_centred_and_has_one_icon_per_pinned_app() {
        let s = Settings::default();
        let l = layout(1920.0, 1080.0, &s, &model());
        assert!((l.dock.center_x() - 960.0).abs() < 0.01);
        let pinned = s.desktop.dock.pinned.len();
        assert_eq!(l.dock_icons.len(), pinned);
        assert_eq!(l.dock.y + l.dock.h, 1080.0 - 16.0);
    }

    #[test]
    fn hidden_dock_takes_no_space() {
        let mut s = Settings::default();
        s.desktop.dock.visible = false;
        let l = layout(1920.0, 1080.0, &s, &model());
        assert_eq!(l.dock.w, 0.0);
        assert!(l.dock_icons.is_empty());
    }

    #[test]
    fn panel_follows_its_edge() {
        let mut s = Settings::default();
        s.desktop.panel.position = Edge::Bottom;
        let l = layout(1600.0, 900.0, &s, &model());
        assert_eq!(l.panel.bottom(), 900.0);
        assert!(l.widget.y > 0.0);

        s.desktop.panel.position = Edge::Left;
        let l = layout(1600.0, 900.0, &s, &model());
        assert_eq!(l.panel.w, s.desktop.panel.size);
        assert_eq!(l.panel.h, 900.0);
    }

    #[test]
    fn dock_is_not_covered_by_the_notification() {
        let s = Settings::default();
        let l = layout(1920.0, 1080.0, &s, &model());
        assert!(!l
            .dock
            .contains(l.notification.center_x(), l.notification.center_y()));
        assert!(l.notification.bottom() < l.dock.y + 40.0);
    }

    #[test]
    fn launcher_is_centred() {
        let s = Settings::default();
        let l = layout(1920.0, 1080.0, &s, &model());
        assert!((l.launcher.center_x() - 960.0).abs() < 0.01);
        assert!((l.launcher.center_y() - 540.0).abs() < 0.01);
    }

    #[test]
    fn every_layout_preset_produces_a_valid_desktop() {
        let screen = Rect::new(0.0, 0.0, 1366.0, 768.0);
        for preset in LayoutPreset::ALL {
            let mut s = Settings::default();
            s.apply_layout_preset(preset);
            let l = layout(1366.0, 768.0, &s, &model());
            for r in [l.panel, l.dock, l.widget, l.notification, l.launcher] {
                assert!(
                    inside(screen, r),
                    "{}: surface outside screen {r:?}",
                    preset.id()
                );
            }
        }
    }

    #[test]
    fn rendering_is_deterministic() {
        let s = Settings::default();
        let theme = s.theme(true);
        let m = model();
        let mut a = Canvas::new(640, 360);
        let mut b = Canvas::new(640, 360);
        render_desktop(&mut a, &theme, &s, &m);
        render_desktop(&mut b, &theme, &s, &m);
        assert_eq!(a.pixmap().data(), b.pixmap().data());
    }

    #[test]
    fn rendering_changes_with_the_accent_colour() {
        let s = Settings::default();
        let m = model();
        let mut a = Canvas::new(320, 200);
        let mut b = Canvas::new(320, 200);
        let blue = s.theme(true);
        let mut green_settings = s.clone();
        green_settings.appearance.accent = Rgba::rgb(0x35, 0xC9, 0x8A);
        let green = green_settings.theme(true);
        render_desktop(&mut a, &blue, &s, &m);
        render_desktop(&mut b, &green, &green_settings, &m);
        assert_ne!(a.pixmap().data(), b.pixmap().data());
    }

    #[test]
    fn every_glass_preset_renders() {
        for preset in GlassPreset::ALL {
            let mut s = Settings::default();
            s.appearance.preset = preset.id().to_string();
            s.appearance.glass = preset.params();
            let theme = s.theme(true);
            let mut c = Canvas::new(320, 200);
            render_desktop(&mut c, &theme, &s, &model());
            assert_eq!(c.width(), 320);
        }
    }

    #[test]
    fn launcher_rendering_dims_the_desktop() {
        let s = Settings::default();
        let theme = s.theme(true);
        let m = model();
        let mut desk = Canvas::new(400, 300);
        let mut launch = Canvas::new(400, 300);
        render_desktop(&mut desk, &theme, &s, &m);
        render_launcher(&mut launch, &theme, &s, &m);
        let sum = |c: &Canvas| -> u64 { c.pixmap().data().iter().map(|b| u64::from(*b)).sum() };
        assert!(sum(&launch) < sum(&desk), "launcher must dim the desktop");
    }

    #[test]
    fn a_component_can_be_painted_alone_on_a_surface_canvas() {
        // A session host paints one component on a small canvas whose origin is
        // moved to the surface position. The result must show the component and
        // must follow the theme.
        let s = Settings::default();
        let theme = s.theme(true);
        let m = model();
        let (w, h) = (960.0_f32, 540.0_f32);
        let l = layout(w, h, &s, &m);

        let paint = |theme: &Theme| -> Vec<u8> {
            let mut surface = Canvas::new(l.panel.w as u32, l.panel.h as u32);
            surface.set_origin(-l.panel.x, -l.panel.y);
            paint_wallpaper_region(&mut surface, theme, (w, h));
            paint_panel(&mut surface, theme, &s, &m, &l, &Hover::default());
            surface.pixmap().data().to_vec()
        };

        let base = paint(&theme);
        assert!(base.chunks(4).any(|px| px[3] > 0), "empty panel surface");

        let mut other = s.clone();
        other.appearance.accent = Rgba::rgb(0x35, 0xC9, 0x8A);
        assert_ne!(base, paint(&other.theme(true)), "panel ignored the theme");
    }

    #[test]
    fn the_launcher_draws_an_empty_state_without_applications() {
        let mut s = Settings::default();
        s.desktop.launcher.show_categories = false;
        let theme = s.theme(true);
        let mut m = model();
        m.apps.clear();
        let mut empty = Canvas::new(800, 600);
        render_launcher(&mut empty, &theme, &s, &m);
        let mut full = Canvas::new(800, 600);
        render_launcher(&mut full, &theme, &s, &model());
        assert_ne!(empty.pixmap().data(), full.pixmap().data());
    }

    #[test]
    fn a_partial_launcher_animation_is_drawn_dimmer() {
        let s = Settings::default();
        let theme = s.theme(true);
        let m = model();
        let mut early = Canvas::new(600, 400);
        let mut done = Canvas::new(600, 400);
        render_launcher_with(&mut early, &theme, &s, &m, 0.0);
        render_launcher_with(&mut done, &theme, &s, &m, 1.0);
        let sum = |c: &Canvas| -> u64 { c.pixmap().data().iter().map(|b| u64::from(*b)).sum() };
        // At zero progress nothing of the launcher is drawn at all.
        assert!(sum(&early) > sum(&done));
    }

    #[test]
    fn typed_query_and_selection_change_the_launcher() {
        let s = Settings::default();
        let theme = s.theme(true);
        let m = model();
        let l = layout(800.0, 600.0, &s, &m);
        let paint = |view: &LauncherView| -> Vec<u8> {
            let mut c = Canvas::new(800, 600);
            paint_wallpaper(&mut c, &theme);
            paint_launcher(&mut c, &theme, &s, &m.apps, &l, view);
            c.pixmap().data().to_vec()
        };
        let plain = paint(&LauncherView::default());
        let typed = paint(&LauncherView {
            query: "term",
            ..LauncherView::default()
        });
        let selected = paint(&LauncherView {
            selected: Some(2),
            ..LauncherView::default()
        });
        let hovered = paint(&LauncherView {
            hover_tile: Some(0),
            ..LauncherView::default()
        });
        assert_ne!(plain, typed, "the query was not drawn");
        assert_ne!(plain, selected, "the selection was not drawn");
        assert_ne!(plain, hovered, "the hover was not drawn");
    }

    #[test]
    fn a_dock_with_no_installed_pin_falls_back_to_the_first_applications() {
        let mut s = Settings::default();
        s.desktop.dock.pinned = vec!["org.example.NotInstalled".into()];
        let m = model();
        let apps = pinned_apps(&s, &m);
        assert_eq!(apps.len(), m.apps.len().min(DOCK_FALLBACK));
        assert!(!apps.is_empty(), "the dock would be an empty card");
        let l = layout(1920.0, 1080.0, &s, &m);
        assert_eq!(l.dock_icons.len(), apps.len());
    }

    #[test]
    fn the_dock_follows_the_pinned_order() {
        let mut s = Settings::default();
        s.desktop.dock.pinned = vec!["org.cmplx.Terminal".into(), "org.cmplx.Files".into()];
        let m = model();
        let order = pinned_apps(&s, &m)
            .iter()
            .map(|a| a.app_id.clone())
            .collect::<Vec<_>>();
        assert_eq!(order, vec!["org.cmplx.Terminal", "org.cmplx.Files"]);
        let l = layout(1920.0, 1080.0, &s, &m);
        assert_eq!(l.dock_icons.len(), 2);
    }

    #[test]
    fn the_launcher_tiles_never_reach_the_footer() {
        let s = Settings::default();
        let theme = s.theme(true);
        let m = model();
        // A 2x 1600 x 900 output is 800 x 450 logical pixels: the launcher card
        // is short and must drop rows and category chips instead of overlapping
        // the footer.
        for screen in [(1600.0, 900.0), (800.0, 450.0), (1024.0, 600.0)] {
            let l = layout(screen.0, screen.1, &s, &m);
            let r = launcher_regions(&theme, &s, m.apps.len(), &l);
            assert!(!r.tiles.is_empty(), "{screen:?} has no tiles");
            for tile in &r.tiles {
                assert!(
                    tile.bottom() <= l.launcher.bottom() - 34.0,
                    "{screen:?}: tile {:?} reaches the footer",
                    tile
                );
            }
        }
    }

    #[test]
    fn a_unicode_application_name_is_elided_on_characters() {
        assert_eq!(elide("Café Something Long", 14, 12), "Café Somethi...");
        assert_eq!(elide("Files", 14, 12), "Files");
        // A name whose 12th byte would be inside a multi-byte character must
        // not panic and must not produce broken UTF-8.
        assert_eq!(
            elide("日本語のアプリケーション名です", 14, 12),
            "日本語のアプリケーション..."
        );
    }

    #[test]
    fn an_empty_search_result_list_draws_the_empty_state() {
        let s = Settings::default();
        let theme = s.theme(true);
        let m = model();
        let l = layout(800.0, 600.0, &s, &m);
        let mut full = Canvas::new(800, 600);
        let mut none = Canvas::new(800, 600);
        paint_wallpaper(&mut full, &theme);
        paint_wallpaper(&mut none, &theme);
        paint_launcher(&mut full, &theme, &s, &m.apps, &l, &LauncherView::default());
        paint_launcher(&mut none, &theme, &s, &[], &l, &LauncherView::default());
        assert_ne!(full.pixmap().data(), none.pixmap().data());
    }

    #[test]
    fn a_hovered_panel_button_is_drawn_differently() {
        let s = Settings::default();
        let theme = s.theme(true);
        let m = model();
        let l = layout(960.0, 540.0, &s, &m);
        let paint = |hover: &Hover| -> Vec<u8> {
            let mut c = Canvas::new(960, 540);
            paint_wallpaper(&mut c, &theme);
            paint_panel(&mut c, &theme, &s, &m, &l, hover);
            c.pixmap().data().to_vec()
        };
        assert_ne!(
            paint(&Hover::default()),
            paint(&Hover {
                panel_launcher: true,
                ..Hover::default()
            })
        );
    }
}
