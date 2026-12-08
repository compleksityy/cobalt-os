//! The Welcome application.
//!
//! First run guidance: theme, accent, layout and gaming status. Every step can
//! be skipped, and the application can be opened again at any time.
//!
//! This build draws the real interface with the shared design system and writes
//! a PNG. It does not yet open a GTK window; that host is added on Fedora.

use std::process::ExitCode;
use system_config::{LayoutPreset, Settings};
use system_theme::{GlassPreset, Rgba, Theme};
use system_ui::{Canvas, Rect, Weight};

const ACCENTS: [(&str, &str); 5] = [
    ("Electric blue", "#3585FF"),
    ("Mint", "#35C98A"),
    ("Amber", "#F2B84B"),
    ("Coral", "#EF6262"),
    ("Violet", "#8B7BFF"),
];

struct Args {
    out: String,
    width: u32,
    height: u32,
    accent: Option<String>,
    mode: Option<String>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            out: "out/welcome.png".into(),
            width: 1000,
            height: 820,
            accent: None,
            mode: None,
        }
    }
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--out" => a.out = value()?,
            "--width" => a.width = value()?.parse().map_err(|_| "bad width")?,
            "--height" => a.height = value()?.parse().map_err(|_| "bad height")?,
            "--accent" => a.accent = Some(value()?),
            "--mode" => a.mode = Some(value()?),
            "--help" | "-h" => {
                println!("welcome [--out FILE] [--width N] [--height N] [--accent #RRGGBB] [--mode light|dark]");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(a)
}

fn card(canvas: &mut Canvas, theme: &Theme, rect: Rect, title: &str, subtitle: &str) {
    let p = &theme.palette;
    canvas.fill_rect(rect, p.surface.with_alpha(200), theme.radius);
    canvas.stroke_rect(rect, p.border.with_alpha(18), theme.radius, 1.0);
    canvas.text(
        title,
        rect.x + 20.0,
        rect.y + 16.0,
        theme.typography.size(0),
        p.text,
        Weight::Medium,
    );
    canvas.text(
        subtitle,
        rect.x + 20.0,
        rect.y + 16.0 + theme.typography.size(0) + 6.0,
        theme.typography.size(-1),
        p.text_secondary,
        Weight::Regular,
    );
}

fn render(canvas: &mut Canvas, theme: &Theme, settings: &Settings) {
    let p = &theme.palette;
    let w = canvas.width() as f32;
    let h = canvas.height() as f32;

    // Backdrop
    canvas.fill_vertical(p.background, p.background.mix(p.surface, 0.6));
    canvas.fill_circle(w * 0.18, h * 0.2, h * 0.5, p.accent.with_alpha(52));
    canvas.fill_circle(
        w * 0.85,
        h * 0.85,
        h * 0.4,
        p.accent_secondary.with_alpha(36),
    );
    canvas.blur_rect(Rect::new(0.0, 0.0, w, h), 90.0);

    // Window body
    let window = Rect::new(28.0, 28.0, w - 56.0, h - 56.0);
    canvas.glass(window, theme);

    let pad = 34.0;
    let body = theme.typography.size(0);
    let small = theme.typography.size(-1);

    // Header
    let icon = Rect::new(window.x + pad, window.y + pad, 36.0, 36.0);
    canvas.fill_rect(
        icon.inset(-8.0),
        p.accent.with_alpha(38),
        theme.radius * 0.8,
    );
    canvas.icon("app-window", icon, p.accent);
    canvas.text(
        "Welcome",
        icon.right() + 16.0,
        icon.y + 2.0,
        theme.typography.size(2),
        p.text,
        Weight::Medium,
    );
    canvas.text(
        "Set up the desktop in a minute. Every step is optional.",
        icon.right() + 16.0,
        icon.y + theme.typography.size(2) + 8.0,
        small,
        p.text_secondary,
        Weight::Regular,
    );

    let os_line = format!(
        "{} \u{00b7} {}",
        system_core::collect().os_name,
        if cfg!(target_os = "linux") {
            "live hardware readings available"
        } else {
            "preview build: hardware readings need Linux"
        }
    );
    let ow = canvas.text_width(&os_line, theme.typography.size(-2), Weight::Regular);
    canvas.text(
        &os_line,
        window.right() - pad - ow,
        icon.y + 8.0,
        theme.typography.size(-2),
        p.text_secondary,
        Weight::Regular,
    );

    // ---- Step 1: look ----
    let step1 = Rect::new(
        window.x + pad,
        icon.bottom() + 40.0,
        window.w - pad * 2.0,
        190.0,
    );
    card(
        canvas,
        theme,
        step1,
        "1. Choose your look",
        "Accent colour and glass strength. You can change these later in Appearance.",
    );

    let mut sx = step1.x + 20.0;
    let sy = step1.y + 74.0;
    for (name, hex) in ACCENTS {
        let colour = Rgba::from_hex(hex).expect("valid accent constant");
        let swatch = Rect::new(sx, sy, 34.0, 34.0);
        canvas.fill_rect(swatch, colour, 17.0);
        if settings.appearance.accent == colour {
            canvas.stroke_rect(swatch.inset(-4.0), p.text.with_alpha(220), 21.0, 2.0);
        }
        canvas.text(
            name,
            swatch.x,
            swatch.bottom() + 8.0,
            theme.typography.size(-2),
            if settings.appearance.accent == colour {
                p.text
            } else {
                p.text_secondary
            },
            Weight::Regular,
        );
        sx += 84.0;
    }

    let mut px = step1.x + 20.0;
    let py = step1.y + 146.0;
    for preset in GlassPreset::ALL {
        let active = settings.appearance.preset == preset.id();
        let chip = Rect::new(px, py, 74.0, 24.0);
        canvas.fill_rect(
            chip,
            if active {
                p.accent.with_alpha(60)
            } else {
                p.elevated.with_alpha(140)
            },
            12.0,
        );
        canvas.text_centred(
            preset.label(),
            chip,
            theme.typography.size(-2),
            if active {
                p.accent_secondary
            } else {
                p.text_secondary
            },
            Weight::Medium,
        );
        px += 82.0;
    }

    // ---- Step 2: layout ----
    let step2 = Rect::new(
        window.x + pad,
        step1.bottom() + 18.0,
        window.w - pad * 2.0,
        172.0,
    );
    card(
        canvas,
        theme,
        step2,
        "2. Pick a desktop layout",
        "Panel and dock placement. Each preset stays fully editable.",
    );

    let mut lx = step2.x + 20.0;
    for (i, preset) in [
        LayoutPreset::DefaultGaming,
        LayoutPreset::Compact,
        LayoutPreset::Productivity,
    ]
    .into_iter()
    .enumerate()
    {
        let tile = Rect::new(lx, step2.y + 70.0, 150.0, 82.0);
        let active = i == 0 && settings.desktop.dock.visible;
        canvas.fill_rect(
            tile,
            if active {
                p.accent.with_alpha(28)
            } else {
                p.elevated.with_alpha(120)
            },
            theme.radius * 0.7,
        );
        // Miniature diagram of the layout.
        let mini = Rect::new(tile.x + 12.0, tile.y + 12.0, 68.0, 46.0);
        canvas.fill_rect(mini, p.background.with_alpha(200), 6.0);
        match preset {
            LayoutPreset::Productivity => {
                canvas.fill_rect(
                    Rect::new(mini.x, mini.y, 10.0, mini.h),
                    p.accent.with_alpha(150),
                    3.0,
                );
                canvas.fill_rect(
                    Rect::new(mini.x, mini.y, mini.w, 6.0),
                    p.accent.with_alpha(150),
                    2.0,
                );
            }
            LayoutPreset::Compact => {
                canvas.fill_rect(
                    Rect::new(mini.x, mini.y, mini.w, 5.0),
                    p.accent.with_alpha(150),
                    2.0,
                );
                canvas.fill_rect(
                    Rect::new(mini.x + 14.0, mini.bottom() - 10.0, mini.w - 28.0, 8.0),
                    p.accent.with_alpha(150),
                    3.0,
                );
            }
            _ => {
                canvas.fill_rect(
                    Rect::new(mini.x, mini.y, mini.w, 6.0),
                    p.accent.with_alpha(150),
                    2.0,
                );
                canvas.fill_rect(
                    Rect::new(mini.x + 18.0, mini.bottom() - 11.0, mini.w - 36.0, 9.0),
                    p.accent.with_alpha(150),
                    4.0,
                );
            }
        }
        canvas.text(
            preset.label(),
            tile.x + 92.0,
            tile.y + 14.0,
            small,
            p.text,
            Weight::Medium,
        );
        canvas.text(
            preset.id(),
            tile.x + 92.0,
            tile.y + 34.0,
            theme.typography.size(-2),
            p.text_secondary,
            Weight::Regular,
        );
        lx += 162.0;
    }

    // ---- Step 3: gaming ----
    let step3 = Rect::new(
        window.x + pad,
        step2.bottom() + 18.0,
        window.w - pad * 2.0,
        156.0,
    );
    card(
        canvas,
        theme,
        step3,
        "3. Gaming is ready",
        "Installed through Flatpak and RPM. Nothing here needs a terminal.",
    );
    let rows = [
        ("Steam, with Proton", "Installed", true),
        ("Gamescope and MangoHud", "Installed", true),
        ("NVIDIA driver", "Open kernel module", true),
        ("ArtCraft Launcher", "Official Flatpak remote", true),
    ];
    let mut ry = step3.y + 70.0;
    for (name, status, ok) in rows {
        canvas.text(name, step3.x + 20.0, ry, small, p.text, Weight::Regular);
        let sw = canvas.text_width(status, small, Weight::Regular);
        canvas.text(
            status,
            step3.right() - 24.0 - sw,
            ry,
            small,
            if ok { p.success } else { p.warning },
            Weight::Regular,
        );
        ry += small + 8.0;
    }

    // ---- Footer ----
    let footer_y = window.bottom() - pad - 40.0;
    let start = Rect::new(window.right() - pad - 150.0, footer_y, 150.0, 40.0);
    canvas.fill_rect(start, p.accent, theme.radius * 0.6);
    canvas.text_centred("Get started", start, body, p.on(p.accent), Weight::Medium);
    let skip_w = canvas.text_width("Skip for now", body, Weight::Medium);
    canvas.text(
        "Skip for now",
        start.x - 24.0 - skip_w,
        footer_y + 11.0,
        body,
        p.text_secondary,
        Weight::Medium,
    );
    canvas.text(
        "You can open Welcome again from Software.",
        window.x + pad,
        footer_y + 11.0,
        small,
        p.text_secondary,
        Weight::Regular,
    );
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let mut settings = Settings::default();
    if let Some(accent) = &args.accent {
        settings.appearance.accent = Rgba::from_hex(accent).map_err(|e| e.to_string())?;
    }
    if let Some(mode) = &args.mode {
        settings.appearance.mode = match mode.as_str() {
            "light" => system_theme::ThemeMode::Light,
            "dark" => system_theme::ThemeMode::Dark,
            other => return Err(format!("unknown mode: {other}")),
        };
    }
    settings = settings.clamped();
    let theme = settings.theme(true);
    let mut canvas = Canvas::new(args.width, args.height);
    render(&mut canvas, &theme, &settings);
    canvas.save_png(&args.out)?;
    println!("wrote {}", args.out);
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("welcome: {e}");
            ExitCode::FAILURE
        }
    }
}
