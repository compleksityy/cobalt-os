//! Turning the shell scene into the pixels of one surface.
//!
//! Every surface is drawn on its own canvas. The canvas origin is moved to the
//! surface position, so the shell code keeps working in whole-screen
//! coordinates and the panel still gets the wallpaper that sits under it. That
//! is what makes the glass on a layer surface look like glass.
//!
//! The renderer stays independent of Wayland: it takes a [`Scene`] and returns a
//! [`Canvas`]. The host decides where those pixels go.

use crate::launcher::LauncherState;
use shell::{DesktopLayout, Hover, LauncherView, ShellModel};
use system_config::Settings;
use system_theme::{Palette, Theme};
use system_ui::{Canvas, Rect};
use system_wayland::Role;

/// One surface's pixels, in the byte order a shared-memory buffer and a cairo
/// ARGB32 surface expect on a little-endian machine: premultiplied BGRA.
#[derive(Clone, PartialEq, Debug)]
pub struct SurfaceImage {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub bgra: Vec<u8>,
}

impl SurfaceImage {
    pub fn from_canvas(canvas: &Canvas) -> Self {
        let source = canvas.pixmap().data();
        let mut bgra = Vec::with_capacity(source.len());
        for px in source.as_chunks::<4>().0 {
            bgra.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
        Self {
            // The buffer is device pixels. The logical size is the surface
            // spec, which the host already has.
            width: canvas.device_width(),
            height: canvas.device_height(),
            scale: canvas.scale(),
            bgra,
        }
    }

    pub fn stride(&self) -> usize {
        self.width as usize * 4
    }

    pub fn byte_len(&self) -> usize {
        self.bgra.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bgra.is_empty()
    }

    /// Back to a canvas, so the headless host can write a PNG.
    pub fn to_canvas(&self) -> Option<Canvas> {
        let mut rgba = Vec::with_capacity(self.bgra.len());
        for px in self.bgra.as_chunks::<4>().0 {
            rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
        Canvas::from_device_rgba8(self.width, self.height, self.scale, &rgba)
    }

    pub fn save_png(&self, path: impl AsRef<std::path::Path>) -> Result<(), String> {
        let canvas = self
            .to_canvas()
            .ok_or_else(|| "surface image has the wrong length".to_string())?;
        canvas.save_png(path)
    }

    /// Rough memory cost of one copy of this surface.
    pub fn memory_bytes(&self) -> usize {
        self.bgra.len()
    }
}

/// Everything a surface needs to draw itself.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub theme: &'a Theme,
    pub settings: &'a Settings,
    pub model: &'a ShellModel,
    pub layout: &'a DesktopLayout,
    pub launcher: &'a LauncherState,
    pub launcher_progress: f32,
    pub hover: &'a Hover,
    pub screen: (f32, f32),
    pub scale: f32,
    /// The whole-screen backdrop, drawn once. Every surface copies the slice
    /// that sits under it instead of redrawing the gradient and the blur.
    pub background: Option<&'a Canvas>,
}

/// What the backdrop was drawn from. A change in any of these makes the cached
/// pixels wrong, so the cache is rebuilt.
///
/// Only what the wallpaper is painted from is in the key. The gradient reads the
/// palette and nothing else, so a typography, radius or glass change keeps the
/// pixels valid and must not cost a new 90 px blur.
#[derive(Clone, PartialEq)]
struct WallpaperKey {
    palette: Palette,
    screen: (u32, u32),
    scale_milli: i32,
    blur: bool,
}

/// The screen backdrop: a gradient with two soft glows, blurred once.
///
/// The blur is the most expensive thing the renderer does, so the backdrop is
/// drawn once and kept. Every surface then copies its slice with
/// [`Canvas::copy_region`]. A theme change, a resize or a change to the blur
/// setting rebuilds it; nothing else does.
#[derive(Default)]
pub struct WallpaperCache {
    key: Option<WallpaperKey>,
    canvas: Option<Canvas>,
}

impl WallpaperCache {
    /// Make sure the backdrop matches `theme` and the screen. Returns true when
    /// it had to be drawn again.
    pub fn ensure(
        &mut self,
        theme: &Theme,
        settings: &Settings,
        screen: (f32, f32),
        scale: f32,
    ) -> bool {
        // Opaque glass hides the blur, so reduced transparency skips it.
        let blur = !settings.accessibility.reduce_transparency;
        let key = WallpaperKey {
            palette: theme.palette,
            screen: (
                screen.0.round().max(1.0) as u32,
                screen.1.round().max(1.0) as u32,
            ),
            scale_milli: (scale * 1000.0) as i32,
            blur,
        };
        if self.key.as_ref() == Some(&key) && self.canvas.is_some() {
            return false;
        }
        let mut canvas = Canvas::with_scale(key.screen.0, key.screen.1, scale);
        shell::paint_wallpaper_region_blur(&mut canvas, theme, screen, blur);
        self.canvas = Some(canvas);
        self.key = Some(key);
        true
    }

    pub fn canvas(&self) -> Option<&Canvas> {
        self.canvas.as_ref()
    }

    /// One copy of the backdrop, in bytes.
    pub fn bytes(&self) -> usize {
        self.canvas
            .as_ref()
            .map(|c| c.pixmap().data().len())
            .unwrap_or(0)
    }

    /// Drop the cached pixels. The next `ensure` draws them again.
    pub fn clear(&mut self) {
        self.key = None;
        self.canvas = None;
    }
}

/// The size of a surface in logical pixels.
pub fn surface_size(role: Role, layout: &DesktopLayout, screen: (f32, f32)) -> (f32, f32) {
    match role {
        Role::Wallpaper | Role::Launcher => screen,
        Role::Panel => (layout.panel.w, layout.panel.h),
        Role::Dock => (layout.dock.w, layout.dock.h),
        Role::Notification => (layout.notification.w, layout.notification.h),
        Role::Widget => (layout.widget.w, layout.widget.h),
    }
}

/// The rect of a surface in screen coordinates.
pub fn surface_rect(role: Role, layout: &DesktopLayout, screen: (f32, f32)) -> Rect {
    match role {
        Role::Wallpaper | Role::Launcher => Rect::new(0.0, 0.0, screen.0, screen.1),
        Role::Panel => layout.panel,
        Role::Dock => layout.dock,
        Role::Notification => layout.notification,
        Role::Widget => layout.widget,
    }
}

/// Draw one surface. `None` means the surface has nothing to show.
pub fn render_surface(scene: &Scene, role: Role) -> Option<Canvas> {
    let (w, h) = surface_size(role, scene.layout, scene.screen);
    if w < 1.0 || h < 1.0 {
        return None;
    }
    if role == Role::Notification && scene.model.notifications.is_empty() {
        return None;
    }
    let rect = surface_rect(role, scene.layout, scene.screen);
    let mut canvas = Canvas::with_scale(w.round() as u32, h.round() as u32, scene.scale);
    if !role.is_fullscreen() {
        // Draw in screen coordinates, so the wallpaper slice under the surface
        // is the real one.
        canvas.set_origin(-rect.x, -rect.y);
    }
    // Reuse the backdrop that was drawn once for the whole screen. The copy is
    // pixel-identical to a fresh gradient, and it costs a memcpy per row.
    let mut reused = false;
    if let Some(background) = scene.background {
        reused = canvas.copy_region(background);
    }
    if !reused {
        shell::paint_wallpaper_region(&mut canvas, scene.theme, scene.screen);
    }
    match role {
        Role::Wallpaper => {}
        Role::Widget => shell::paint_widget(
            &mut canvas,
            scene.theme,
            scene.settings,
            scene.model,
            scene.layout,
        ),
        Role::Notification => {
            shell::paint_notification(&mut canvas, scene.theme, scene.model, scene.layout)
        }
        Role::Panel => shell::paint_panel(
            &mut canvas,
            scene.theme,
            scene.settings,
            scene.model,
            scene.layout,
            scene.hover,
        ),
        Role::Dock => shell::paint_dock(
            &mut canvas,
            scene.theme,
            scene.settings,
            scene.model,
            scene.layout,
            scene.hover,
        ),
        Role::Launcher => {
            // The launcher draws its search results, not every installed
            // application, so a typed query narrows the visible tiles.
            let apps: Vec<shell::AppEntry> = scene
                .launcher
                .results()
                .iter()
                .map(|item| shell::AppEntry {
                    app_id: item.app_id.clone(),
                    name: item.name.clone(),
                    category: item.category.clone(),
                })
                .collect();
            let view = LauncherView {
                progress: scene.launcher_progress,
                query: scene.launcher.query(),
                selected: scene.launcher.selected(),
                hover_tile: scene.hover.launcher_tile,
                hover_search: scene.hover.launcher_search,
            };
            shell::paint_launcher(
                &mut canvas,
                scene.theme,
                scene.settings,
                &apps,
                scene.layout,
                &view,
            );
        }
    }
    Some(canvas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell::{layout, ShellModel};
    use system_config::Settings;

    fn setup() -> (Settings, Theme, ShellModel, DesktopLayout, LauncherState) {
        let settings = Settings::default();
        let theme = settings.theme(true);
        let model = ShellModel::with_defaults("21:42".into(), "Mon 8 Dec".into());
        let layout = layout(1280.0, 720.0, &settings, &model);
        (settings, theme, model, layout, LauncherState::default())
    }

    fn scene<'a>(
        theme: &'a Theme,
        settings: &'a Settings,
        model: &'a ShellModel,
        layout: &'a DesktopLayout,
        launcher: &'a LauncherState,
        hover: &'a Hover,
    ) -> Scene<'a> {
        Scene {
            theme,
            settings,
            model,
            layout,
            launcher,
            launcher_progress: 1.0,
            hover,
            screen: (1280.0, 720.0),
            scale: 1.0,
            background: None,
        }
    }

    #[test]
    fn a_panel_surface_is_the_size_of_the_panel() {
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let s = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        let canvas = render_surface(&s, Role::Panel).expect("panel");
        assert_eq!(canvas.width(), 1280);
        assert_eq!(canvas.height(), settings.desktop.panel.size as u32);
        assert_eq!(canvas.origin(), (-0.0, -0.0));
    }

    #[test]
    fn a_widget_surface_keeps_its_screen_position_as_its_origin() {
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let s = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        let canvas = render_surface(&s, Role::Widget).expect("widget");
        assert_eq!(canvas.origin(), (-layout.widget.x, -layout.widget.y));
        assert_eq!(canvas.width(), layout.widget.w as u32);
    }

    #[test]
    fn a_hidden_component_has_no_surface() {
        let (mut settings, _, mut model, layout, launcher) = setup();
        settings.desktop.dock.visible = false;
        model.notifications.clear();
        let theme = settings.theme(true);
        let hover = Hover::default();
        let s = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        assert!(render_surface(&s, Role::Notification).is_none());
    }

    #[test]
    fn every_surface_has_visible_pixels() {
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let s = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        for role in Role::ALL {
            let canvas = render_surface(&s, role).unwrap_or_else(|| panic!("{role} missing"));
            assert!(
                canvas.pixmap().data().chunks(4).any(|px| px[3] > 0),
                "{role} rendered nothing"
            );
        }
    }

    #[test]
    fn the_launcher_surface_covers_the_screen_and_takes_the_keyboard() {
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let s = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        let canvas = render_surface(&s, Role::Launcher).expect("launcher");
        assert_eq!((canvas.width(), canvas.height()), (1280, 720));
        assert_eq!(Role::Launcher.keyboard().id(), "exclusive");
    }

    #[test]
    fn the_cached_backdrop_gives_a_full_screen_surface_the_same_pixels() {
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let mut cache = WallpaperCache::default();
        assert!(cache.ensure(&theme, &settings, (1280.0, 720.0), 1.0));
        let background = cache.canvas().expect("backdrop");
        let mut cached = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        cached.background = Some(background);
        let with_cache = render_surface(&cached, Role::Launcher).expect("launcher");
        let fresh = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        let without = render_surface(&fresh, Role::Launcher).expect("launcher");
        assert_eq!(with_cache.pixmap().data(), without.pixmap().data());
    }

    #[test]
    fn a_small_surface_takes_the_real_backdrop_not_a_blur_of_its_own_edges() {
        // A 36 px panel cannot blur a 90 px radius without clamping at its own
        // border. The cache gives it the pixels that are really behind it, so the
        // two paths differ on purpose.
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let mut cache = WallpaperCache::default();
        assert!(cache.ensure(&theme, &settings, (1280.0, 720.0), 1.0));
        let mut cached = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        cached.background = cache.canvas();
        let with_cache = render_surface(&cached, Role::Panel).expect("panel");
        let fresh = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        let without = render_surface(&fresh, Role::Panel).expect("panel");
        assert_ne!(with_cache.pixmap().data(), without.pixmap().data());
    }

    #[test]
    fn the_cache_is_reused_until_something_it_depends_on_changes() {
        let (mut settings, theme, _, _, _) = setup();
        let mut cache = WallpaperCache::default();
        assert!(cache.ensure(&theme, &settings, (1280.0, 720.0), 1.0));
        assert!(!cache.ensure(&theme, &settings, (1280.0, 720.0), 1.0));
        assert_eq!(cache.bytes(), 1280 * 720 * 4);
        // A resize invalidates it.
        assert!(cache.ensure(&theme, &settings, (1920.0, 1080.0), 1.0));
        assert_eq!(cache.bytes(), 1920 * 1080 * 4);
        // So does turning transparency off, because the blur is skipped then.
        settings.accessibility.reduce_transparency = true;
        let plain = settings.theme(true);
        assert!(cache.ensure(&plain, &settings, (1920.0, 1080.0), 1.0));
        // And the pixel content really differs without the blur.
        let blurred = {
            let mut c = Canvas::with_scale(64, 64, 1.0);
            shell::paint_wallpaper_region_blur(&mut c, &theme, (1280.0, 720.0), true);
            c
        };
        let flat = {
            let mut c = Canvas::with_scale(64, 64, 1.0);
            shell::paint_wallpaper_region_blur(&mut c, &plain, (1280.0, 720.0), false);
            c
        };
        assert_ne!(blurred.pixmap().data(), flat.pixmap().data());
    }

    #[test]
    fn a_typography_change_keeps_the_cached_backdrop() {
        let (settings, theme, _, _, _) = setup();
        let mut cache = WallpaperCache::default();
        assert!(cache.ensure(&theme, &settings, (1280.0, 720.0), 1.0));
        let mut retyped = theme.clone();
        retyped.typography.base_size += 1.0;
        assert!(
            !cache.ensure(&retyped, &settings, (1280.0, 720.0), 1.0),
            "a font size has no effect on the wallpaper"
        );
    }

    #[test]
    fn a_scaled_surface_owns_device_pixels_and_round_trips() {
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let mut scaled = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        scaled.scale = 2.0;
        let canvas = render_surface(&scaled, Role::Panel).expect("panel");
        assert_eq!(canvas.width(), 1280, "logical width stays the layout width");
        assert_eq!(canvas.device_width(), 2560);
        assert_eq!(canvas.device_height(), canvas.height() * 2);
        let image = SurfaceImage::from_canvas(&canvas);
        assert_eq!(image.width, 2560);
        assert_eq!(image.stride(), 2560 * 4);
        let back = image.to_canvas().expect("canvas");
        assert_eq!(back.device_width(), canvas.device_width());
        assert_eq!(back.width(), 1280);
        assert_eq!(back.pixmap().data(), canvas.pixmap().data());
    }

    #[test]
    fn a_fractional_surface_round_trips_without_whole_factor_rounding() {
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let mut scaled = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        scaled.scale = 1.5;
        let canvas = render_surface(&scaled, Role::Panel).expect("panel");
        assert_eq!(canvas.width(), 1280);
        assert_eq!(canvas.device_width(), 1920);
        let image = SurfaceImage::from_canvas(&canvas);
        assert_eq!(image.width, 1920);
        assert_eq!(image.scale, 1.5);
        let back = image.to_canvas().expect("canvas");
        assert_eq!(back.width(), 1280);
        assert_eq!(back.pixmap().data(), canvas.pixmap().data());
    }

    #[test]
    fn the_cache_stores_device_pixels_at_a_high_dpi_scale() {
        let (settings, theme, _, _, _) = setup();
        let mut cache = WallpaperCache::default();
        assert!(cache.ensure(&theme, &settings, (1280.0, 720.0), 2.0));
        assert_eq!(cache.bytes(), 1280 * 720 * 4 * 4);
        let canvas = cache.canvas().expect("backdrop");
        assert_eq!(canvas.width(), 1280);
        assert_eq!(canvas.device_width(), 2560);
    }

    #[test]
    fn an_image_round_trips_through_the_byte_format() {
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let s = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        let canvas = render_surface(&s, Role::Panel).expect("panel");
        let image = SurfaceImage::from_canvas(&canvas);
        assert_eq!(image.stride(), canvas.width() as usize * 4);
        assert_eq!(
            image.byte_len(),
            (canvas.width() * canvas.height() * 4) as usize
        );
        let back = image.to_canvas().expect("canvas");
        assert_eq!(back.pixmap().data(), canvas.pixmap().data());
        // BGRA of an opaque blue pixel keeps its alpha.
        assert_eq!(image.bgra[3], 255);
    }

    #[test]
    fn a_surface_can_be_written_to_a_png() {
        let (settings, theme, model, layout, launcher) = setup();
        let hover = Hover::default();
        let s = scene(&theme, &settings, &model, &layout, &launcher, &hover);
        let canvas = render_surface(&s, Role::Dock).expect("dock");
        let image = SurfaceImage::from_canvas(&canvas);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dock.png");
        image.save_png(&path).expect("png");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[1..4], b"PNG");
    }
}
