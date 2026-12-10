//! Turning a rendered surface into a cairo surface, once.
//!
//! A `SurfaceImage` is premultiplied BGRA, the byte order of a cairo ARGB32
//! surface on a little-endian machine. The image is converted when it changes,
//! not on every draw: an expose event then paints the existing surface instead
//! of copying the whole buffer again.

use gtk4 as gtk;

use crate::render::SurfaceImage;

/// A cairo surface and the device size it was built for.
pub(super) struct Rendered {
    surface: gtk::cairo::ImageSurface,
    width: u32,
    height: u32,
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
            width: image.width,
            height: image.height,
        })
    }
}

/// The factor that maps one buffer pixel to one logical surface pixel.
///
/// GDK paints a widget in logical units and applies the surface scale to the
/// whole widget afterwards. At 1.5 the buffer is 1.5 times the widget size, so
/// the buffer is painted at 2/3 of its size. The compositor then scales the
/// widget by 1.5 and one buffer pixel reaches one device pixel. Deriving the
/// factor from the allocated widget size also absorbs the one-pixel rounding
/// that the fractional-scale protocol allows.
pub(super) fn paint_scale(buffer: u32, logical: i32) -> f64 {
    if buffer == 0 || logical <= 0 {
        return 1.0;
    }
    logical as f64 / buffer as f64
}

/// Paint one surface into a widget's cairo context.
///
/// `logical_width` and `logical_height` are the widget's allocated size in
/// application pixels. The image is mapped to exactly that rectangle, so the
/// pixels never depend on the scale value reported earlier by GDK.
pub(super) fn paint(
    cr: &gtk::cairo::Context,
    rendered: Option<&Rendered>,
    logical_width: i32,
    logical_height: i32,
) {
    let Some(rendered) = rendered else {
        return;
    };
    let _ = cr.save();
    cr.scale(
        paint_scale(rendered.width, logical_width),
        paint_scale(rendered.height, logical_height),
    );
    let _ = cr.set_source_surface(&rendered.surface, 0.0, 0.0);
    let _ = cr.paint();
    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_supported_scale_maps_the_buffer_exactly() {
        // A 1600 px logical output at each scale: buffer_size x inverse == 1600.
        for (scale, buffer) in [
            (1.0, 1600),
            (1.25, 2000),
            (1.5, 2400),
            (1.75, 2800),
            (2.0, 3200),
        ] {
            let inverse = paint_scale(buffer, 1600);
            let mapped = buffer as f64 * inverse;
            assert!(
                (mapped - 1600.0).abs() < 0.001,
                "scale {scale} did not map back to 1600, got {mapped}"
            );
            assert!(
                (1.0 / inverse - scale).abs() < 0.001,
                "scale {scale} produced an inverse of {inverse}"
            );
        }
    }

    #[test]
    fn rounding_at_a_fractional_scale_stays_subpixel() {
        // 1067 logical pixels at 1.5 allocate 1601 buffer pixels (half away
        // from zero), not 1600. The widget is still 1067 wide.
        let inverse = paint_scale(1601, 1067);
        let device = 1601.0 * inverse * 1.5;
        assert!(
            (device - 1600.5).abs() < 0.001,
            "the rounded buffer covered {device} device pixels"
        );
        assert_eq!(paint_scale(0, 1067), 1.0);
        assert_eq!(paint_scale(1600, 0), 1.0);
    }
}
