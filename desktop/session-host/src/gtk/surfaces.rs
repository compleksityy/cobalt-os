//! Creating and updating the layer surfaces.
//!
//! One window per shell component. The window is turned into a layer surface
//! before it is realised, gets the plan's layer, anchors, margins, exclusive
//! zone and keyboard mode, and draws the buffer the session gives it.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge as ShellEdge, LayerShell};

use crate::host::HostError;
use crate::render::SurfaceImage;
use system_wayland::{Role, SurfaceSpec};

use super::input;
use super::render::{self, Rendered};
use super::{keyboard, layer, GtkHost};

/// One surface window and the pixels it shows.
pub(super) struct Surface {
    pub(super) window: gtk::ApplicationWindow,
    area: gtk::DrawingArea,
    image: Rc<RefCell<Option<Rendered>>>,
}

pub(super) fn create(host: &mut GtkHost, spec: &SurfaceSpec) -> Result<(), HostError> {
    let window = gtk::ApplicationWindow::builder()
        .application(&host.application)
        .title(spec.namespace())
        .build();
    window.set_decorated(false);
    window.set_resizable(false);

    // Sizes are printed once, so a surface that lands in the wrong place can
    // be diagnosed from the session log.
    eprintln!(
        "cobalt-session: {} surface {}x{} at ({}, {}) layer {} keyboard {}",
        spec.role,
        spec.width,
        spec.height,
        spec.rect.x,
        spec.rect.y,
        spec.layer.id(),
        spec.keyboard.id()
    );

    // Turn the window into a layer-shell surface before it is realised.
    window.init_layer_shell();
    window.set_layer(layer(spec.layer));
    window.set_namespace(Some(spec.namespace()));
    window.set_anchor(ShellEdge::Top, spec.anchors.top);
    window.set_anchor(ShellEdge::Bottom, spec.anchors.bottom);
    window.set_anchor(ShellEdge::Left, spec.anchors.left);
    window.set_anchor(ShellEdge::Right, spec.anchors.right);
    window.set_margin(ShellEdge::Top, spec.margins.top.round() as i32);
    window.set_margin(ShellEdge::Right, spec.margins.right.round() as i32);
    window.set_margin(ShellEdge::Bottom, spec.margins.bottom.round() as i32);
    window.set_margin(ShellEdge::Left, spec.margins.left.round() as i32);
    window.set_exclusive_zone(spec.exclusive_zone);
    window.set_keyboard_mode(keyboard(spec.keyboard));

    // A layer surface that is anchored on one edge only takes its size from
    // the window's default size, so it has to be set explicitly. The size is
    // logical; the buffer is allocated at the display scale, including a
    // fractional one.
    window.set_default_size(spec.width as i32, spec.height as i32);
    let area = gtk::DrawingArea::new();
    area.set_content_width(spec.width as i32);
    area.set_content_height(spec.height as i32);
    area.set_size_request(spec.width as i32, spec.height as i32);
    let image: Rc<RefCell<Option<Rendered>>> = Rc::new(RefCell::new(None));
    let for_draw = image.clone();
    area.set_draw_func(move |area, cr, _, _| {
        render::paint(cr, for_draw.borrow().as_ref(), area.width(), area.height());
    });
    window.set_child(Some(&area));

    input::attach(&window, spec.rect, host.queue.clone());

    window.present();
    host.surfaces.insert(
        spec.role,
        Surface {
            window,
            area,
            image,
        },
    );
    Ok(())
}

pub(super) fn update(
    host: &mut GtkHost,
    spec: &SurfaceSpec,
    image: &SurfaceImage,
) -> Result<(), HostError> {
    let Some(surface) = host.surfaces.get_mut(&spec.role) else {
        return Err(HostError::Update {
            role: spec.role,
            reason: "the surface was not created".into(),
        });
    };
    let first = surface.image.borrow().is_none();
    *surface.image.borrow_mut() = Rendered::new(image);
    if first {
        // One line per surface, so a live run shows the real device buffer
        // next to the logical size in the creation line.
        eprintln!(
            "cobalt-session: {} buffer {}x{} at scale {}",
            spec.role, image.width, image.height, image.scale
        );
    }
    surface.area.queue_draw();
    Ok(())
}

pub(super) fn destroy(host: &mut GtkHost, role: Role) {
    if let Some(surface) = host.surfaces.remove(&role) {
        surface.window.destroy();
    }
}
