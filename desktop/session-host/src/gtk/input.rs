//! GTK pointer and key events, converted to the session's plain input types.
//!
//! The controllers never touch the session. They push into a queue that the
//! frame timer drains, so there is no reference cycle between the windows and
//! the session that owns them.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;

use crate::input::{Key, KeyEvent, Modifiers, NamedKey, Point, PointerButton, PointerEvent};
use system_ui::Rect;

/// An event from a GTK controller, in screen coordinates.
#[derive(Clone, Debug)]
pub(super) enum HostInput {
    Pointer(PointerEvent),
    Key(KeyEvent),
}

/// Attach the pointer, scroll and key controllers for one surface.
pub(super) fn attach(
    window: &gtk::ApplicationWindow,
    rect: Rect,
    queue: Rc<RefCell<VecDeque<HostInput>>>,
) {
    let motion = gtk::EventControllerMotion::new();
    let motion_queue = queue.clone();
    motion.connect_motion(move |_, x, y| {
        motion_queue
            .borrow_mut()
            .push_back(HostInput::Pointer(PointerEvent::Move {
                at: Point::new(rect.x + x as f32, rect.y + y as f32),
            }));
    });
    let leave_queue = queue.clone();
    motion.connect_leave(move |_| {
        leave_queue
            .borrow_mut()
            .push_back(HostInput::Pointer(PointerEvent::Leave));
    });
    window.add_controller(motion);

    let click = gtk::GestureClick::new();
    // Button 0 means "any button". The session needs left for activation and
    // right for closing the launcher; the GTK default only reports the primary.
    click.set_button(0);
    let press_queue = queue.clone();
    click.connect_pressed(move |gesture, _count, x, y| {
        let Some(button) = pointer_button(gesture.current_button()) else {
            return;
        };
        let at = Point::new(rect.x + x as f32, rect.y + y as f32);
        let mut queue = press_queue.borrow_mut();
        // The session owns double-click detection and its own slop, so a press
        // and its release are queued as a pair. The button is passed through:
        // a right click closes the launcher.
        queue.push_back(HostInput::Pointer(PointerEvent::Press { button, at }));
        queue.push_back(HostInput::Pointer(PointerEvent::Release { button, at }));
    });
    window.add_controller(click);

    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    let scroll_queue = queue.clone();
    scroll.connect_scroll(move |_, _, dy| {
        scroll_queue
            .borrow_mut()
            .push_back(HostInput::Pointer(PointerEvent::Scroll {
                at: Point::new(rect.center_x(), rect.center_y()),
                delta: -dy as f32,
            }));
        gtk::glib::Propagation::Stop
    });
    window.add_controller(scroll);

    // Only the launcher takes the keyboard, but adding the controller to every
    // surface keeps focus changes harmless.
    let key_queue = queue;
    let controller = gtk::EventControllerKey::new();
    controller.connect_key_pressed(move |_, keyval, _, state| {
        let modifiers = Modifiers {
            shift: state.contains(gtk::gdk::ModifierType::SHIFT_MASK),
            control: state.contains(gtk::gdk::ModifierType::CONTROL_MASK),
            alt: state.contains(gtk::gdk::ModifierType::ALT_MASK),
            logo: state.contains(gtk::gdk::ModifierType::SUPER_MASK),
        };
        let Some(key) = map_key(keyval) else {
            return gtk::glib::Propagation::Proceed;
        };
        key_queue
            .borrow_mut()
            .push_back(HostInput::Key(KeyEvent { key, modifiers }));
        gtk::glib::Propagation::Stop
    });
    window.add_controller(controller);
}

/// GDK uses the Linux button numbers: 1 left, 2 middle, 3 right.
fn pointer_button(number: u32) -> Option<PointerButton> {
    match number {
        1 => Some(PointerButton::Left),
        2 => Some(PointerButton::Middle),
        3 => Some(PointerButton::Right),
        _ => None,
    }
}

/// Map a GDK key to a session key.
fn map_key(keyval: gtk::gdk::Key) -> Option<Key> {
    use gtk::gdk::Key as GKey;
    // `gdk::Key` is a newtype with associated constants, not an enum, so the
    // comparison is done with `==` rather than a match.
    let named = if keyval == GKey::Escape {
        Some(NamedKey::Escape)
    } else if keyval == GKey::Return || keyval == GKey::KP_Enter {
        Some(NamedKey::Enter)
    } else if keyval == GKey::Tab {
        Some(NamedKey::Tab)
    } else if keyval == GKey::BackSpace {
        Some(NamedKey::Backspace)
    } else if keyval == GKey::space {
        Some(NamedKey::Space)
    } else if keyval == GKey::Up {
        Some(NamedKey::ArrowUp)
    } else if keyval == GKey::Down {
        Some(NamedKey::ArrowDown)
    } else if keyval == GKey::Left {
        Some(NamedKey::ArrowLeft)
    } else if keyval == GKey::Right {
        Some(NamedKey::ArrowRight)
    } else if keyval == GKey::Home {
        Some(NamedKey::Home)
    } else if keyval == GKey::End {
        Some(NamedKey::End)
    } else if keyval == GKey::Page_Up {
        Some(NamedKey::PageUp)
    } else if keyval == GKey::Page_Down {
        Some(NamedKey::PageDown)
    } else if keyval == GKey::Super_L
        || keyval == GKey::Super_R
        || keyval == GKey::Meta_L
        || keyval == GKey::Meta_R
    {
        Some(NamedKey::Super)
    } else {
        None
    };
    if let Some(named) = named {
        return Some(Key::Named(named));
    }
    keyval.to_unicode().and_then(|c| {
        if c.is_control() {
            None
        } else {
            Some(Key::Char(c))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_keys_keep_their_meaning() {
        assert_eq!(
            map_key(gtk::gdk::Key::Escape),
            Some(Key::Named(NamedKey::Escape))
        );
        assert_eq!(
            map_key(gtk::gdk::Key::Return),
            Some(Key::Named(NamedKey::Enter))
        );
        assert_eq!(map_key(gtk::gdk::Key::Tab), Some(Key::Named(NamedKey::Tab)));
        assert_eq!(
            map_key(gtk::gdk::Key::BackSpace),
            Some(Key::Named(NamedKey::Backspace))
        );
        assert_eq!(
            map_key(gtk::gdk::Key::Super_L),
            Some(Key::Named(NamedKey::Super))
        );
    }

    #[test]
    fn printable_characters_survive_the_mapping() {
        assert_eq!(map_key(gtk::gdk::Key::a), Some(Key::Char('a')));
        assert_eq!(map_key(gtk::gdk::Key::_1), Some(Key::Char('1')));
        // Space is a named key so the launcher can activate a result while the
        // results hold focus; `typed_char` still turns it into a space.
        assert_eq!(
            map_key(gtk::gdk::Key::space),
            Some(Key::Named(NamedKey::Space))
        );
        assert_eq!(KeyEvent::named(NamedKey::Space).typed_char(), Some(' '));
    }

    #[test]
    fn every_pointer_button_keeps_its_identity() {
        assert_eq!(pointer_button(1), Some(PointerButton::Left));
        assert_eq!(pointer_button(2), Some(PointerButton::Middle));
        assert_eq!(pointer_button(3), Some(PointerButton::Right));
        assert_eq!(pointer_button(8), None, "side buttons have no target");
    }
}
