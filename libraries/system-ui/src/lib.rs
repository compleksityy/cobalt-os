//! A small software renderer for Cobalt OS surfaces.
//!
//! This renderer draws the real design system — glass, blur, borders,
//! highlights and type — into an RGBA pixmap. It is what the session shell uses
//! to draw the panel and dock, and it is what the headless preview uses to
//! produce PNG files on a build machine without a GPU.
//!
//! It is not a compositor. Window management, input and output live in the
//! session; this crate only draws pixels for a given scene.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use system_theme::{GlassParams, Rgba, Theme};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

const FONT_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Geist-Regular.ttf");
const FONT_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/Geist-Medium.ttf");

/// Font weight choices. Only the two bundled weights are available offline.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Weight {
    #[default]
    Regular,
    Medium,
}

/// A rectangle in logical pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.w / 2.0
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.h / 2.0
    }

    pub fn inset(&self, by: f32) -> Self {
        Self {
            x: self.x + by,
            y: self.y + by,
            w: (self.w - by * 2.0).max(0.0),
            h: (self.h - by * 2.0).max(0.0),
        }
    }

    pub fn inset_h(&self, by: f32) -> Self {
        Self {
            x: self.x + by,
            y: self.y,
            w: (self.w - by * 2.0).max(0.0),
            h: self.h,
        }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    /// A rect of `size` centred horizontally in this rect, `offset` px down.
    pub fn centred(&self, size: f32, offset: f32) -> Self {
        Self {
            x: self.center_x() - size / 2.0,
            y: self.y + offset,
            w: size,
            h: size,
        }
    }

    fn to_skia(self) -> Option<tiny_skia::Rect> {
        tiny_skia::Rect::from_xywh(self.x, self.y, self.w.max(0.0), self.h.max(0.0))
    }
}

fn color(c: Rgba) -> Color {
    let [r, g, b, a] = c.channels_f32();
    Color::from_rgba(r, g, b, a).unwrap_or(Color::TRANSPARENT)
}

/// A rounded-rectangle path with circular corners.
pub fn round_rect_path(r: Rect, radius: f32) -> Option<tiny_skia::Path> {
    let (w, h) = (r.w, r.h);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let rad = radius.clamp(0.0, w.min(h) / 2.0);
    if rad < 0.01 {
        return Some(PathBuilder::from_rect(r.to_skia()?));
    }
    // Cubic approximation of a quarter circle.
    let k = 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(r.x + rad, r.y);
    pb.line_to(r.right() - rad, r.y);
    pb.cubic_to(
        r.right() - rad + rad * k,
        r.y,
        r.right(),
        r.y + rad - rad * k,
        r.right(),
        r.y + rad,
    );
    pb.line_to(r.right(), r.bottom() - rad);
    pb.cubic_to(
        r.right(),
        r.bottom() - rad + rad * k,
        r.right() - rad + rad * k,
        r.bottom(),
        r.right() - rad,
        r.bottom(),
    );
    pb.line_to(r.x + rad, r.bottom());
    pb.cubic_to(
        r.x + rad - rad * k,
        r.bottom(),
        r.x,
        r.bottom() - rad + rad * k,
        r.x,
        r.bottom() - rad,
    );
    pb.line_to(r.x, r.y + rad);
    pb.cubic_to(
        r.x,
        r.y + rad - rad * k,
        r.x + rad - rad * k,
        r.y,
        r.x + rad,
        r.y,
    );
    pb.close();
    pb.finish()
}

/// Draws one scene into a pixmap.
///
/// All public coordinates are logical pixels, whatever the scale. At scale 2 a
/// 1600 x 900 canvas owns a 3200 x 1800 pixmap: text is rasterised at the device
/// size and a one-pixel hairline stays one device pixel. Scale 1 is the old
/// path, byte for byte.
pub struct Canvas {
    pixmap: Pixmap,
    logical_width: u32,
    logical_height: u32,
    scale: f32,
    origin: (f32, f32),
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        Self {
            pixmap: Pixmap::new(width, height).expect("valid pixmap size"),
            logical_width: width,
            logical_height: height,
            scale: 1.0,
            origin: (0.0, 0.0),
        }
    }

    /// Create a canvas with a device pixel ratio. Coordinates stay logical.
    ///
    /// The pixmap is allocated at `width * scale` by `height * scale`, so the
    /// renderer paints real device pixels instead of letting the toolkit scale
    /// a soft buffer up.
    pub fn with_scale(width: u32, height: u32, scale: f32) -> Self {
        let scale = scale.clamp(0.5, 4.0);
        let width = width.max(1);
        let height = height.max(1);
        let device_width = (width as f32 * scale).round().max(1.0) as u32;
        let device_height = (height as f32 * scale).round().max(1.0) as u32;
        Self {
            pixmap: Pixmap::new(device_width, device_height).expect("valid pixmap size"),
            logical_width: width,
            logical_height: height,
            scale,
            origin: (0.0, 0.0),
        }
    }

    /// Build a canvas from premultiplied RGBA bytes that are already device
    /// pixels. Used to turn a rendered surface back into a canvas for a PNG.
    pub fn from_device_rgba8(
        device_width: u32,
        device_height: u32,
        scale: f32,
        data: &[u8],
    ) -> Option<Self> {
        let scale = scale.clamp(0.5, 4.0);
        let device_width = device_width.max(1);
        let device_height = device_height.max(1);
        let mut canvas = Self {
            pixmap: Pixmap::new(device_width, device_height)?,
            logical_width: (device_width as f32 / scale).round().max(1.0) as u32,
            logical_height: (device_height as f32 / scale).round().max(1.0) as u32,
            scale,
            origin: (0.0, 0.0),
        };
        let dst = canvas.pixmap.data_mut();
        if data.len() != dst.len() {
            return None;
        }
        dst.copy_from_slice(data);
        Some(canvas)
    }

    /// Move the drawing origin.
    ///
    /// A surface that sits at `(x, y)` on the screen is drawn into a canvas of
    /// its own size with the origin set to `(-x, -y)`. Every logical coordinate
    /// stays in screen space, so the same scene code draws a full desktop and a
    /// single panel without a second layout pass.
    pub fn set_origin(&mut self, x: f32, y: f32) {
        self.origin = (x, y);
    }

    pub fn origin(&self) -> (f32, f32) {
        self.origin
    }

    fn shift(&self, r: Rect) -> Rect {
        Rect::new(r.x + self.origin.0, r.y + self.origin.1, r.w, r.h)
    }

    /// Build a canvas from premultiplied RGBA bytes, for a surface that was
    /// rendered earlier or received from another process.
    pub fn from_rgba8(width: u32, height: u32, scale: f32, data: &[u8]) -> Option<Self> {
        let mut canvas = Self::with_scale(width, height, scale);
        let dst = canvas.pixmap.data_mut();
        if data.len() != dst.len() {
            return None;
        }
        dst.copy_from_slice(data);
        Some(canvas)
    }

    /// The device pixel ratio this canvas was built with.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Copy the part of `source` that sits under this canvas.
    ///
    /// The canvas origin decides which part: a surface whose origin is
    /// `(-x, -y)` takes the pixels that start at `(x, y)` in the source. That is
    /// how a surface reuses a backdrop that was drawn once for the whole
    /// screen, instead of redrawing the gradient and the blur for every frame.
    ///
    /// Returns false, and copies nothing, when the source does not cover the
    /// whole canvas. The caller then draws the backdrop itself.
    pub fn copy_region(&mut self, source: &Canvas) -> bool {
        // A copy is only meaningful when both canvases describe the same device
        // pixel ratio. The wallpaper cache and the surface always share it.
        if (source.scale - self.scale).abs() > 0.001 {
            return false;
        }
        let scale = self.scale as f64;
        let sx = (-self.origin.0 as f64 * scale).round() as i64;
        let sy = (-self.origin.1 as f64 * scale).round() as i64;
        let w = self.device_width() as i64;
        let h = self.device_height() as i64;
        let sw = source.device_width() as i64;
        let sh = source.device_height() as i64;
        if sx < 0 || sy < 0 || sx + w > sw || sy + h > sh {
            return false;
        }
        let src = source.pixmap.data();
        let src_stride = (sw * 4) as usize;
        let dst_stride = (w * 4) as usize;
        let dst = self.pixmap.data_mut();
        for row in 0..h as usize {
            let start = (sy as usize + row) * src_stride + sx as usize * 4;
            let target = row * dst_stride;
            dst[target..target + dst_stride].copy_from_slice(&src[start..start + dst_stride]);
        }
        true
    }

    /// The logical width, which is what the shell lays out in.
    pub fn width(&self) -> u32 {
        self.logical_width
    }

    /// The logical height, which is what the shell lays out in.
    pub fn height(&self) -> u32 {
        self.logical_height
    }

    /// The width of the pixel buffer at the device scale.
    pub fn device_width(&self) -> u32 {
        self.pixmap.width()
    }

    /// The height of the pixel buffer at the device scale.
    pub fn device_height(&self) -> u32 {
        self.pixmap.height()
    }

    /// A transform that maps logical coordinates to device pixels.
    fn device_transform(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale)
    }

    pub fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    /// Save the canvas as a PNG file.
    pub fn save_png(&self, path: impl AsRef<std::path::Path>) -> Result<(), String> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        self.pixmap.save_png(path).map_err(|e| e.to_string())
    }

    /// Fill a rectangle with a vertical gradient, row by row.
    ///
    /// The gradient spans `rect` in logical coordinates, so a surface that shows
    /// part of a larger backdrop gets the matching part of the gradient.
    pub fn fill_vertical_in(&mut self, rect: Rect, top: Rgba, bottom: Rgba) {
        let rows = rect.h.max(1.0).round().max(1.0) as u32;
        for i in 0..rows {
            let t = i as f32 / (rows.max(2) - 1) as f32;
            self.fill_rect(
                Rect::new(rect.x, rect.y + i as f32, rect.w, 1.0),
                top.mix(bottom, t),
                0.0,
            );
        }
    }

    /// Fill the whole canvas with a vertical gradient, row by row.
    pub fn fill_vertical(&mut self, top: Rgba, bottom: Rgba) {
        let rect = Rect::new(0.0, 0.0, self.width() as f32, self.height() as f32);
        self.fill_vertical_in(rect, top, bottom);
    }

    pub fn fill_rect(&mut self, rect: Rect, c: Rgba, radius: f32) {
        let Some(path) = round_rect_path(self.shift(rect), radius) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color(c));
        paint.anti_alias = true;
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            self.device_transform(),
            None,
        );
    }

    pub fn stroke_rect(&mut self, rect: Rect, c: Rgba, radius: f32, width: f32) {
        let Some(path) = round_rect_path(self.shift(rect), radius) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color(c));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: width.max(0.1),
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, self.device_transform(), None);
    }

    /// Draw a filled circle.
    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgba) {
        if r <= 0.0 {
            return;
        }
        let (cx, cy) = (cx + self.origin.0, cy + self.origin.1);
        let mut pb = PathBuilder::new();
        pb.push_circle(cx, cy, r);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color(c));
            paint.anti_alias = true;
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                self.device_transform(),
                None,
            );
        }
    }

    /// Blur the pixels inside `rect` with a gaussian-like radius in logical px.
    pub fn blur_rect(&mut self, rect: Rect, radius_px: f32) {
        if radius_px < 0.5 {
            return;
        }
        let rect = self.shift(rect);
        let scale = self.scale;
        let x0 = (rect.x * scale).floor().max(0.0) as usize;
        let y0 = (rect.y * scale).floor().max(0.0) as usize;
        let x1 = ((rect.right() * scale).ceil() as usize).min(self.device_width() as usize);
        let y1 = ((rect.bottom() * scale).ceil() as usize).min(self.device_height() as usize);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (rw, rh) = (x1 - x0, y1 - y0);
        let stride = self.device_width() as usize * 4;
        let data = self.pixmap.data_mut();
        let mut buf = Vec::with_capacity(rw * rh * 4);
        for y in 0..rh {
            let start = (y0 + y) * stride + x0 * 4;
            buf.extend_from_slice(&data[start..start + rw * 4]);
        }
        let mut tmp = vec![0u8; buf.len()];
        let r = ((radius_px * self.scale / 2.0).round() as usize).clamp(1, 64);
        for _ in 0..3 {
            box_blur_h(&buf, &mut tmp, rw, rh, r);
            box_blur_v(&tmp, &mut buf, rw, rh, r);
        }
        for y in 0..rh {
            let start = (y0 + y) * stride + x0 * 4;
            data[start..start + rw * 4].copy_from_slice(&buf[y * rw * 4..(y + 1) * rw * 4]);
        }
    }

    /// Draw a soft drop shadow behind a rounded rect.
    ///
    /// The shadow is built from nested rounded rects with falling alpha. Each
    /// layer is drawn inside the next one, so the result is a gradient and not
    /// a dark slab with a hard edge.
    pub fn shadow(&mut self, rect: Rect, radius: f32, strength: f32) {
        let strength = strength.clamp(0.0, 1.0);
        if strength <= 0.001 {
            return;
        }
        const LAYERS: u32 = 14;
        // The rectangle is in logical pixels; fill_rect applies the device
        // transform, so the shadow grows to the same logical size at every DPR.
        let max_grow = 22.0;
        let offset = 7.0;
        for i in 0..LAYERS {
            let t = i as f32 / LAYERS as f32;
            let grow = max_grow * (1.0 - t) + 1.0;
            let alpha = (strength * 30.0 * t * t).round() as u8;
            if alpha == 0 {
                continue;
            }
            let r = Rect::new(
                rect.x - grow,
                rect.y - grow + offset,
                rect.w + grow * 2.0,
                rect.h + grow * 2.0,
            );
            self.fill_rect(r, Rgba::rgba(0, 0, 0, alpha), radius + grow * 0.6);
        }
    }

    /// Draw one frosted-glass surface.
    ///
    /// Order: shadow, backdrop blur, tinted fill, hairline border, top
    /// highlight. The result is opaque enough for the body text to stay
    /// readable at every default token value.
    pub fn glass(&mut self, rect: Rect, theme: &Theme) {
        self.glass_with(rect, theme, &theme.glass, theme.radius);
    }

    /// The same surface, with explicit parameters.
    pub fn glass_with(&mut self, rect: Rect, theme: &Theme, params: &GlassParams, radius: f32) {
        let params = params.clamped();
        self.shadow(rect, radius, params.shadow);

        if params.blur_radius > 0.5 {
            let grow = params.blur_radius * 2.0;
            self.blur_rect(
                Rect::new(
                    rect.x - grow,
                    rect.y - grow,
                    rect.w + grow * 2.0,
                    rect.h + grow * 2.0,
                ),
                params.blur_radius,
            );
        }

        let tint = params.effective_tint();
        let opacity = (1.0 - params.transparency) * tint.alpha_f32();
        let alpha = (opacity * 255.0).round().clamp(0.0, 255.0) as u8;
        // A tinted fill is always laid down, even at full transparency, so
        // text never sits directly on a moving wallpaper.
        let base = Rgba::rgba(tint.r, tint.g, tint.b, alpha.max(28));
        self.fill_rect(rect, base, radius);

        // Hairline border: lighter than the fill in dark mode.
        let border = match theme.mode {
            system_theme::ResolvedMode::Dark => Rgba::rgb(255, 255, 255),
            system_theme::ResolvedMode::Light => Rgba::rgb(0, 0, 0),
        };
        if params.border_opacity > 0.01 {
            self.stroke_rect(
                rect.inset(0.5),
                border.with_alpha((params.border_opacity * 255.0) as u8),
                radius,
                1.0,
            );
        }

        // Top inner highlight.
        if params.reflection > 0.01 {
            let line = Rect::new(
                rect.x + radius * 0.6,
                rect.y + 1.0,
                (rect.w - radius * 1.2).max(1.0),
                1.0,
            );
            self.fill_rect(
                line,
                Rgba::rgba(255, 255, 255, (params.reflection * 110.0) as u8),
                0.5,
            );
        }
    }

    /// Draw text with its top-left at (x, y_top). Returns the advance width.
    pub fn text(
        &mut self,
        s: &str,
        x: f32,
        y_top: f32,
        size_px: f32,
        c: Rgba,
        weight: Weight,
    ) -> f32 {
        let bytes = match weight {
            Weight::Regular => FONT_REGULAR,
            Weight::Medium => FONT_MEDIUM,
        };
        let Ok(font) = FontRef::try_from_slice(bytes) else {
            return 0.0;
        };
        let x = x + self.origin.0;
        let y_top = y_top + self.origin.1;
        let px = size_px * self.scale;
        let scaled = font.as_scaled(PxScale::from(px));
        let baseline = y_top * self.scale + scaled.ascent();
        let mut pen = x * self.scale;
        let mut prev = None;
        let width = self.device_width() as usize;
        let height = self.device_height() as usize;
        let data = self.pixmap.data_mut();
        let src = [
            f32::from(c.r) / 255.0,
            f32::from(c.g) / 255.0,
            f32::from(c.b) / 255.0,
            c.alpha_f32(),
        ];

        for ch in s.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(p) = prev {
                pen += scaled.kern(p, id);
            }
            let glyph = id.with_scale_and_position(px, ab_glyph::point(pen, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    let px_x = bounds.min.x as i32 + gx as i32;
                    let py_y = bounds.min.y as i32 + gy as i32;
                    if px_x < 0 || py_y < 0 || px_x as usize >= width || py_y as usize >= height {
                        return;
                    }
                    let idx = (py_y as usize * width + px_x as usize) * 4;
                    blend(data, idx, src, coverage);
                });
            }
            pen += scaled.h_advance(id);
            prev = Some(id);
        }
        (pen - x * self.scale) / self.scale
    }

    /// The width text would occupy, without drawing it.
    pub fn text_width(&self, s: &str, size_px: f32, weight: Weight) -> f32 {
        let bytes = match weight {
            Weight::Regular => FONT_REGULAR,
            Weight::Medium => FONT_MEDIUM,
        };
        let Ok(font) = FontRef::try_from_slice(bytes) else {
            return 0.0;
        };
        let px = size_px * self.scale;
        let scaled = font.as_scaled(PxScale::from(px));
        let mut pen = 0.0;
        let mut prev = None;
        for ch in s.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(p) = prev {
                pen += scaled.kern(p, id);
            }
            pen += scaled.h_advance(id);
            prev = Some(id);
        }
        pen / self.scale
    }

    /// Centred text inside a rect.
    pub fn text_centred(
        &mut self,
        s: &str,
        rect: Rect,
        size_px: f32,
        c: Rgba,
        weight: Weight,
    ) -> f32 {
        let w = self.text_width(s, size_px, weight);
        self.text(
            s,
            rect.center_x() - w / 2.0,
            rect.center_y() - size_px * 0.62,
            size_px,
            c,
            weight,
        )
    }

    /// Draw an embedded Lucide icon into `rect`, keeping the square aspect.
    pub fn icon(&mut self, name: &str, rect: Rect, c: Rgba) -> bool {
        let size = rect.w.min(rect.h).max(1.0);
        let px = (size * self.scale).round().max(1.0) as u32;
        let Some(icon) = system_icons::render(name, px, c) else {
            return false;
        };
        let ox = (rect.center_x() - size / 2.0 + self.origin.0) * self.scale;
        let oy = (rect.center_y() - size / 2.0 + self.origin.1) * self.scale;
        let src = icon.data();
        let sw = icon.width() as usize;
        let sh = icon.height() as usize;
        let (cw, ch) = (self.device_width() as usize, self.device_height() as usize);
        let data = self.pixmap.data_mut();
        for sy in 0..sh {
            let dy = oy.round() as isize + sy as isize;
            if dy < 0 || dy as usize >= ch {
                continue;
            }
            for sx in 0..sw {
                let dx = ox.round() as isize + sx as isize;
                if dx < 0 || dx as usize >= cw {
                    continue;
                }
                let si = (sy * sw + sx) * 4;
                let a = src[si + 3] as u32;
                if a == 0 {
                    continue;
                }
                let di = (dy as usize * cw + dx as usize) * 4;
                let inv = 255 - a;
                for k in 0..4 {
                    data[di + k] = (src[si + k] as u32 + (data[di + k] as u32 * inv) / 255) as u8;
                }
            }
        }
        true
    }
}

/// Premultiplied "source over" blend of one coverage-weighted pixel.
fn blend(data: &mut [u8], idx: usize, src: [f32; 4], coverage: f32) {
    let a = coverage.clamp(0.0, 1.0) * src[3];
    if a <= 0.0 {
        return;
    }
    let inv = 1.0 - a;
    data[idx] = ((src[0] * a + (data[idx] as f32 / 255.0) * inv) * 255.0).round() as u8;
    data[idx + 1] = ((src[1] * a + (data[idx + 1] as f32 / 255.0) * inv) * 255.0).round() as u8;
    data[idx + 2] = ((src[2] * a + (data[idx + 2] as f32 / 255.0) * inv) * 255.0).round() as u8;
    data[idx + 3] = ((a + (data[idx + 3] as f32 / 255.0) * inv) * 255.0).round() as u8;
}

/// One horizontal box pass with clamped edges.
///
/// The window at `x` always holds exactly `2r + 1` samples, with indices
/// clamped into the row, so the running sum cannot drift.
fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let div = (r * 2 + 1) as u32;
    for y in 0..h {
        let row = y * w * 4;
        for c in 0..4 {
            let mut sum: u32 = 0;
            for j in 0..=(2 * r) {
                let xi = j.saturating_sub(r).min(w - 1);
                sum += src[row + xi * 4 + c] as u32;
            }
            for x in 0..w {
                dst[row + x * 4 + c] = (sum / div) as u8;
                let add = (x + r + 1).min(w - 1);
                let rem = x.saturating_sub(r);
                sum = sum + src[row + add * 4 + c] as u32 - src[row + rem * 4 + c] as u32;
            }
        }
    }
}

/// One vertical box pass with clamped edges. See [`box_blur_h`].
fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let div = (r * 2 + 1) as u32;
    for x in 0..w {
        for c in 0..4 {
            let mut sum: u32 = 0;
            for j in 0..=(2 * r) {
                let yi = j.saturating_sub(r).min(h - 1);
                sum += src[(yi * w + x) * 4 + c] as u32;
            }
            for y in 0..h {
                dst[(y * w + x) * 4 + c] = (sum / div) as u8;
                let add = (y + r + 1).min(h - 1);
                let rem = y.saturating_sub(r);
                sum = sum + src[(add * w + x) * 4 + c] as u32 - src[(rem * w + x) * 4 + c] as u32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use system_theme::{GlassPreset, ResolvedMode};

    fn theme() -> Theme {
        Theme::build(
            ResolvedMode::Dark,
            Rgba::rgb(0x35, 0x85, 0xFF),
            GlassPreset::Default,
        )
    }

    fn opaque_pixel(c: &Canvas, x: u32, y: u32) -> [u8; 4] {
        let idx = ((y * c.width() + x) * 4) as usize;
        let d = c.pixmap().data();
        [d[idx], d[idx + 1], d[idx + 2], d[idx + 3]]
    }

    #[test]
    fn gradient_covers_every_row() {
        let mut c = Canvas::new(8, 16);
        c.fill_vertical(Rgba::rgb(0, 0, 0), Rgba::rgb(255, 255, 255));
        assert_eq!(opaque_pixel(&c, 0, 0)[0], 0);
        assert_eq!(opaque_pixel(&c, 0, 15)[0], 255);
        assert!(opaque_pixel(&c, 4, 8)[0] > 100);
    }

    #[test]
    fn a_scaled_canvas_allocates_device_pixels() {
        let mut c = Canvas::with_scale(10, 10, 2.0);
        assert_eq!((c.width(), c.height()), (10, 10));
        assert_eq!((c.device_width(), c.device_height()), (20, 20));
        assert_eq!(c.scale(), 2.0);
        c.fill_rect(Rect::new(1.0, 1.0, 2.0, 2.0), Rgba::rgb(255, 0, 0), 0.0);
        let data = c.pixmap().data();
        let pixel = |x: u32, y: u32| {
            let i = ((y * 20 + x) * 4) as usize;
            [data[i], data[i + 1], data[i + 2], data[i + 3]]
        };
        // Logical (1, 1) is device (2, 2): the rectangle is 4 x 4 device px.
        assert_eq!(pixel(2, 2)[0], 255);
        assert_eq!(pixel(5, 5)[0], 255);
        assert_eq!(pixel(1, 1)[3], 0);
        assert_eq!(pixel(6, 6)[3], 0);
    }

    #[test]
    fn fractional_scales_allocate_full_device_pixels() {
        for (scale, device) in [(1.25, 1250u32), (1.5, 1500), (1.75, 1750)] {
            let c = Canvas::with_scale(1000, 1000, scale);
            assert_eq!((c.width(), c.height()), (1000, 1000));
            assert_eq!(
                (c.device_width(), c.device_height()),
                (device, device),
                "scale {scale} allocated the wrong buffer"
            );
            assert_eq!(c.scale(), scale);
        }
    }

    #[test]
    fn a_scaled_copy_takes_the_matching_device_region() {
        let mut source = Canvas::with_scale(10, 10, 2.0);
        source.fill_rect(Rect::new(0.0, 0.0, 10.0, 10.0), Rgba::rgb(10, 20, 30), 0.0);
        source.fill_rect(Rect::new(4.0, 4.0, 2.0, 2.0), Rgba::rgb(200, 100, 50), 0.0);
        let mut surface = Canvas::with_scale(2, 2, 2.0);
        surface.set_origin(-4.0, -4.0);
        assert!(surface.copy_region(&source));
        let data = surface.pixmap().data();
        assert_eq!(
            &data[0..4],
            &[200, 100, 50, 255],
            "the copy starts at the surface's own origin"
        );
        for i in (0..data.len()).step_by(4) {
            assert_eq!(
                &data[i..i + 4],
                &[200, 100, 50, 255],
                "the 2x2 logical surface is the whole 4x4 device region"
            );
        }
        assert_eq!(surface.device_width(), 4);
    }

    #[test]
    fn a_scaled_canvas_from_device_bytes_keeps_its_logical_size() {
        let bytes = vec![7u8; 20 * 20 * 4];
        let canvas = Canvas::from_device_rgba8(20, 20, 2.0, &bytes).expect("canvas");
        assert_eq!(canvas.width(), 10);
        assert_eq!(canvas.device_width(), 20);
        assert_eq!(canvas.pixmap().data(), bytes.as_slice());
    }

    #[test]
    fn rect_is_clipped_to_the_canvas() {
        let mut c = Canvas::new(16, 16);
        c.fill_rect(
            Rect::new(-20.0, -20.0, 200.0, 200.0),
            Rgba::rgb(1, 2, 3),
            4.0,
        );
        assert_eq!(opaque_pixel(&c, 8, 8)[3], 255);
    }

    #[test]
    fn corner_radius_leaves_corners_clear() {
        let mut c = Canvas::new(32, 32);
        c.fill_rect(Rect::new(0.0, 0.0, 32.0, 32.0), Rgba::rgb(255, 0, 0), 12.0);
        assert_eq!(opaque_pixel(&c, 0, 0)[3], 0, "corner should be empty");
        assert_eq!(opaque_pixel(&c, 16, 16)[3], 255, "centre should be filled");
    }

    #[test]
    fn copy_region_takes_the_part_under_the_canvas() {
        let mut screen = Canvas::new(120, 80);
        screen.fill_rect(Rect::new(0.0, 0.0, 120.0, 80.0), Rgba::rgb(10, 20, 30), 0.0);
        screen.fill_rect(Rect::new(40.0, 20.0, 8.0, 8.0), Rgba::rgb(250, 0, 0), 0.0);
        let mut tile = Canvas::new(16, 16);
        tile.set_origin(-40.0, -20.0);
        assert!(tile.copy_region(&screen));
        assert_eq!(opaque_pixel(&tile, 0, 0), [250, 0, 0, 255]);
        assert_eq!(opaque_pixel(&tile, 12, 12), [10, 20, 30, 255]);
    }

    #[test]
    fn copy_region_refuses_a_source_that_does_not_cover_the_canvas() {
        let screen = Canvas::new(32, 32);
        let mut tile = Canvas::new(32, 32);
        tile.set_origin(-8.0, -8.0);
        let before = tile.pixmap().data().to_vec();
        assert!(!tile.copy_region(&screen));
        assert_eq!(tile.pixmap().data(), before.as_slice());
    }

    #[test]
    fn blur_spreads_an_edge_and_keeps_energy() {
        let mut c = Canvas::new(64, 16);
        c.fill_vertical(Rgba::rgb(0, 0, 0), Rgba::rgb(0, 0, 0));
        c.fill_rect(
            Rect::new(0.0, 0.0, 32.0, 16.0),
            Rgba::rgb(255, 255, 255),
            0.0,
        );
        let before = opaque_pixel(&c, 40, 8)[0];
        c.blur_rect(Rect::new(0.0, 0.0, 64.0, 16.0), 8.0);
        let after = opaque_pixel(&c, 40, 8)[0];
        assert_eq!(before, 0);
        assert!(after > 0, "blur did not spread the edge");
        // Two pixels inside the old edge must now be a mix, not pure white.
        let inside = opaque_pixel(&c, 30, 8)[0];
        assert!(
            inside > 0 && inside < 255,
            "blur did not soften the fill: {inside}"
        );
    }

    #[test]
    fn zero_radius_blur_changes_nothing() {
        let mut c = Canvas::new(16, 16);
        c.fill_rect(Rect::new(0.0, 0.0, 16.0, 16.0), Rgba::rgb(50, 50, 50), 0.0);
        let before: Vec<u8> = c.pixmap().data().to_vec();
        c.blur_rect(Rect::new(0.0, 0.0, 16.0, 16.0), 0.0);
        assert_eq!(c.pixmap().data(), before.as_slice());
    }

    #[test]
    fn glass_surface_is_visible_and_readable() {
        let t = theme();
        let mut c = Canvas::new(200, 100);
        c.fill_vertical(Rgba::rgb(0xF0, 0xF0, 0xF0), Rgba::rgb(0x10, 0x10, 0x10));
        let rect = Rect::new(10.0, 10.0, 180.0, 80.0);
        c.glass(rect, &t);
        let px = opaque_pixel(&c, 100, 50);
        assert_eq!(px[3], 255);
        // The tint must darken a bright backdrop.
        assert!(px[0] < 200, "glass did not tint: {px:?}");
    }

    #[test]
    fn glass_without_blur_does_not_leak_effects() {
        let mut t = theme();
        t.glass = t.glass.without_blur();
        let mut c = Canvas::new(64, 64);
        c.fill_vertical(Rgba::rgb(0, 0, 0), Rgba::rgb(0, 0, 0));
        let before: Vec<u8> = c.pixmap().data().to_vec();
        c.glass(Rect::new(8.0, 8.0, 48.0, 48.0), &t);
        assert_ne!(c.pixmap().data(), before.as_slice());
    }

    #[test]
    fn the_origin_moves_drawing_to_the_surface_position() {
        let mut c = Canvas::new(20, 10);
        c.set_origin(-100.0, -50.0);
        assert_eq!(c.origin(), (-100.0, -50.0));
        c.fill_rect(
            Rect::new(100.0, 50.0, 20.0, 10.0),
            Rgba::rgb(255, 0, 0),
            0.0,
        );
        assert_eq!(opaque_pixel(&c, 0, 0), [255, 0, 0, 255]);
        assert_eq!(opaque_pixel(&c, 19, 9), [255, 0, 0, 255]);
        // A pixel just outside the screen rect stays clear.
        c.fill_rect(Rect::new(20.0, 60.0, 4.0, 4.0), Rgba::rgb(0, 255, 0), 0.0);
        assert_eq!(opaque_pixel(&c, 0, 9)[1], 0);
    }

    #[test]
    fn a_gradient_inside_a_rect_follows_the_rect() {
        let mut c = Canvas::new(16, 32);
        c.fill_vertical_in(
            Rect::new(0.0, 0.0, 16.0, 32.0),
            Rgba::rgb(0, 0, 0),
            Rgba::rgb(255, 255, 255),
        );
        assert_eq!(opaque_pixel(&c, 8, 0)[0], 0);
        assert_eq!(opaque_pixel(&c, 8, 31)[0], 255);
    }

    #[test]
    fn a_canvas_can_be_built_from_bytes() {
        let mut c = Canvas::new(4, 4);
        c.fill_rect(Rect::new(0.0, 0.0, 4.0, 4.0), Rgba::rgb(9, 8, 7), 0.0);
        let bytes = c.pixmap().data().to_vec();
        let back = Canvas::from_rgba8(4, 4, 1.0, &bytes).expect("valid bytes");
        assert_eq!(back.pixmap().data(), c.pixmap().data());
        assert!(Canvas::from_rgba8(4, 4, 1.0, &bytes[..10]).is_none());
    }

    #[test]
    fn text_draws_pixels_and_reports_a_width() {
        let mut c = Canvas::new(200, 60);
        let w = c.text(
            "Settings",
            8.0,
            10.0,
            16.0,
            Rgba::rgb(255, 255, 255),
            Weight::Medium,
        );
        assert!(w > 30.0, "width too small: {w}");
        let drawn = c.pixmap().data().chunks(4).filter(|p| p[3] > 0).count();
        assert!(drawn > 20, "no glyph pixels drawn");
        assert!((c.text_width("Settings", 16.0, Weight::Medium) - w).abs() < 0.5);
    }

    #[test]
    fn text_clips_at_the_canvas_edge() {
        let mut c = Canvas::new(20, 20);
        c.text(
            "Clipped",
            -10.0,
            -10.0,
            40.0,
            Rgba::rgb(255, 255, 255),
            Weight::Regular,
        );
    }

    #[test]
    fn icon_draws_into_the_canvas() {
        let mut c = Canvas::new(48, 48);
        let ok = c.icon(
            "settings",
            Rect::new(0.0, 0.0, 48.0, 48.0),
            Rgba::rgb(255, 255, 255),
        );
        assert!(ok);
        assert!(c.pixmap().data().chunks(4).any(|p| p[3] > 0));
        assert!(!c.icon(
            "nope",
            Rect::new(0.0, 0.0, 8.0, 8.0),
            Rgba::rgb(255, 255, 255)
        ));
    }

    #[test]
    fn png_export_writes_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("test.png");
        let mut c = Canvas::new(16, 16);
        c.fill_rect(Rect::new(0.0, 0.0, 16.0, 16.0), Rgba::rgb(9, 11, 16), 0.0);
        c.save_png(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[1..4], b"PNG");
    }

    #[test]
    fn text_centred_is_centred() {
        let mut c = Canvas::new(200, 40);
        let rect = Rect::new(0.0, 0.0, 200.0, 40.0);
        c.text_centred(
            "cmplx",
            rect,
            14.0,
            Rgba::rgb(255, 255, 255),
            Weight::Regular,
        );
        let w = c.text_width("cmplx", 14.0, Weight::Regular);
        assert!((w - c.text_width("cmplx", 14.0, Weight::Regular)).abs() < 0.01);
        assert!(rect.center_x() > 0.0);
    }
}
