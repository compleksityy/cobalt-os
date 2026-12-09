//! Turning a rendered surface into a cairo surface, once.
//!
//! A `SurfaceImage` is premultiplied BGRA, the byte order of a cairo ARGB32
//! surface on a little-endian machine. The image is converted when it changes,
//! not on every draw: an expose event then paints the existing surface instead
//! of copying the whole buffer again.

use gtk4 as gtk;

use crate::render::SurfaceImage;

/// A cairo surface and the device scale it was built for.
pub(super) struct Rendered {
    surface: gtk::cairo::ImageSurface,
    scale: f32,
}

impl Rendered {
    pub(super) fn new(image: &SurfaceImage) -> Option<Self> {
        if image.width == 0 || image.height == 0 || image.is_empty() {
            return None;
        }
        let stride = gtk::cairo::Format::ARgb32
            .stride_for_width(image.width)
            .ok()? as usize;
        let mut data = vec![0u8; stride.checked_mul(image.height as usize)?];
        let row_bytes = image.width as usize * 4;
        if row_bytes > stride {
            return None;
        }
        let source = image.bgra.as_slice();
        for row in 0..image.height as usize {
            let from = row * row_bytes;
            let to = row * stride;
            data[to..to + row_bytes].copy_from_slice(&source[from..from + row_bytes]);
        }
        let surface = gtk::cairo::ImageSurface::create_for_data(
            data,
            gtk::cairo::Format::ARgb32,
            image.width as i32,
            image.height as i32,
            stride as i32,
        )
        .ok()?;
        Some(Self {
            surface,
            scale: image.scale.max(0.5),
        })
    }
}

/// Paint one surface into a widget's cairo context.
///
/// GTK draws widgets in logical coordinates and applies the display scale to
/// the context. The buffer is in device pixels, so the inverse scale maps one
/// image pixel to one device pixel. At scale 1 this is a plain 1:1 paint.
pub(super) fn paint(cr: &gtk::cairo::Context, rendered: Option<&Rendered>) {
    let Some(rendered) = rendered else {
        return;
    };
    let _ = cr.save();
    let inverse = 1.0 / rendered.scale as f64;
    cr.scale(inverse, inverse);
    let _ = cr.set_source_surface(&rendered.surface, 0.0, 0.0);
    let _ = cr.paint();
    let _ = cr.restore();
}
