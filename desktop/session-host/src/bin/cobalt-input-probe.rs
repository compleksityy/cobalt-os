//! `cobalt-input-probe` injects pointer input into a running wlroots compositor.
//!
//! It is a test tool, not part of the desktop. It creates a
//! `zwlr_virtual_pointer_v1` device and keeps it alive while it reads commands
//! from standard input. The compositor treats the device like an ordinary
//! pointer, so the session host receives real `wl_pointer` events through GTK,
//! not synthetic calls into the session. No physical mouse is involved.
//!
//! The virtual pointer protocol is a wlroots extension. sway, Hyprland, labwc,
//! river and Wayfire offer it; KWin does not. A compositor without the protocol
//! exits with a clear message.
//!
//! Commands, one per line:
//!
//! ```text
//! move X Y        move to a logical screen position
//! motion DX DY    move by a relative amount
//! press [button]  press left (default), middle or right
//! release [button]
//! click [button]  press and release
//! scroll VALUE    positive scrolls down
//! wait MS
//! quit
//! ```

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("cobalt-input-probe needs Linux and the wlr virtual pointer protocol");
    std::process::exit(2);
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::{BufRead, Write};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::wl_pointer::{Axis, ButtonState};
    use wayland_client::protocol::wl_registry::{self, WlRegistry};
    use wayland_client::protocol::wl_seat::{self, WlSeat};
    use wayland_client::{Connection, Dispatch, QueueHandle};
    use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::{
        self, ZwlrVirtualPointerManagerV1,
    };
    use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::{
        self, ZwlrVirtualPointerV1,
    };

    const BTN_LEFT: u32 = 0x110;
    const BTN_RIGHT: u32 = 0x111;
    const BTN_MIDDLE: u32 = 0x112;

    struct State {
        seat: Option<WlSeat>,
        capabilities: u32,
    }

    impl Dispatch<WlRegistry, GlobalListContents> for State {
        fn event(
            _state: &mut Self,
            _registry: &WlRegistry,
            _event: wl_registry::Event,
            _data: &GlobalListContents,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<WlSeat, ()> for State {
        fn event(
            state: &mut Self,
            _seat: &WlSeat,
            event: wl_seat::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wl_seat::Event::Capabilities { capabilities } = event {
                state.capabilities = capabilities
                    .into_result()
                    .map(|caps| caps.bits())
                    .unwrap_or(0);
            }
        }
    }

    impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for State {
        fn event(
            _state: &mut Self,
            _manager: &ZwlrVirtualPointerManagerV1,
            _event: zwlr_virtual_pointer_manager_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<ZwlrVirtualPointerV1, ()> for State {
        fn event(
            _state: &mut Self,
            _pointer: &ZwlrVirtualPointerV1,
            _event: zwlr_virtual_pointer_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    fn now_ms() -> u32 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u32)
            .unwrap_or(0)
    }

    fn button(name: &str) -> Result<u32, String> {
        match name {
            "left" | "" => Ok(BTN_LEFT),
            "right" => Ok(BTN_RIGHT),
            "middle" => Ok(BTN_MIDDLE),
            other => Err(format!("unknown button {other:?}")),
        }
    }

    pub fn main() {
        if let Err(error) = run() {
            eprintln!("cobalt-input-probe: {error}");
            std::process::exit(1);
        }
    }

    fn run() -> Result<(), String> {
        let connection =
            Connection::connect_to_env().map_err(|e| format!("cannot connect to Wayland: {e}"))?;
        let (globals, mut events) = registry_queue_init::<State>(&connection)
            .map_err(|e| format!("cannot read the registry: {e}"))?;
        let qh = events.handle();
        let manager: ZwlrVirtualPointerManagerV1 = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("this compositor has no zwlr_virtual_pointer_manager_v1: {e}"))?;
        let seat = globals.bind::<WlSeat, _, _>(&qh, 1..=1, ()).ok();
        let mut state = State {
            seat,
            capabilities: 0,
        };
        events
            .roundtrip(&mut state)
            .map_err(|e| format!("registry round trip failed: {e}"))?;

        let pointer = manager.create_virtual_pointer(state.seat.as_ref(), &qh, ());
        events
            .roundtrip(&mut state)
            .map_err(|e| format!("the compositor refused the virtual pointer: {e}"))?;
        // Give GTK time to see the new seat capability and create its wl_pointer.
        std::thread::sleep(Duration::from_millis(600));
        eprintln!(
            "cobalt-input-probe: pointer ready (seat capabilities {:#x})",
            state.capabilities
        );
        println!("ready");
        std::io::stdout()
            .flush()
            .map_err(|e| format!("cannot write to stdout: {e}"))?;

        let stdin = std::io::stdin();
        let mut position = (0.0f64, 0.0f64);
        let mut moved = false;
        for line in stdin.lock().lines() {
            let line = line.map_err(|e| format!("cannot read stdin: {e}"))?;
            let command = line.trim();
            if command.is_empty() || command.starts_with('#') {
                continue;
            }
            if command == "quit" {
                break;
            }
            apply(&connection, &pointer, command, &mut position, &mut moved)?;
            println!("ok {command}");
            std::io::stdout()
                .flush()
                .map_err(|e| format!("cannot write to stdout: {e}"))?;
        }
        pointer.destroy();
        let _ = connection.flush();
        Ok(())
    }

    fn apply(
        connection: &Connection,
        pointer: &ZwlrVirtualPointerV1,
        command: &str,
        position: &mut (f64, f64),
        moved: &mut bool,
    ) -> Result<(), String> {
        let mut words = command.split_whitespace();
        let verb = words.next().unwrap_or("");
        let first = words.next();
        let second = words.next();
        match verb {
            "move" => {
                let x: f64 = first
                    .ok_or("move needs X Y")?
                    .parse()
                    .map_err(|_| "bad X")?;
                let y: f64 = second
                    .ok_or("move needs X Y")?
                    .parse()
                    .map_err(|_| "bad Y")?;
                if !*moved {
                    // The starting position is not specified. A large negative
                    // motion clamps at the top-left corner on every wlroots
                    // compositor, which gives a known origin.
                    pointer.motion(now_ms(), -100_000.0, -100_000.0);
                    pointer.frame();
                    let _ = connection.flush();
                    std::thread::sleep(Duration::from_millis(80));
                    *position = (0.0, 0.0);
                    *moved = true;
                }
                pointer.motion(now_ms(), x - position.0, y - position.1);
                pointer.frame();
                *position = (x, y);
            }
            "motion" => {
                let dx: f64 = first
                    .ok_or("motion needs DX DY")?
                    .parse()
                    .map_err(|_| "bad DX")?;
                let dy: f64 = second
                    .ok_or("motion needs DX DY")?
                    .parse()
                    .map_err(|_| "bad DY")?;
                pointer.motion(now_ms(), dx, dy);
                pointer.frame();
                *position = (position.0 + dx, position.1 + dy);
                *moved = true;
            }
            "press" => {
                let code = button(first.unwrap_or(""))?;
                pointer.button(now_ms(), code, ButtonState::Pressed);
                pointer.frame();
            }
            "release" => {
                let code = button(first.unwrap_or(""))?;
                pointer.button(now_ms(), code, ButtonState::Released);
                pointer.frame();
            }
            "click" => {
                let code = button(first.unwrap_or(""))?;
                pointer.button(now_ms(), code, ButtonState::Pressed);
                pointer.frame();
                let _ = connection.flush();
                std::thread::sleep(Duration::from_millis(40));
                pointer.button(now_ms(), code, ButtonState::Released);
                pointer.frame();
            }
            "scroll" => {
                let value: f64 = first
                    .ok_or("scroll needs VALUE")?
                    .parse()
                    .map_err(|_| "bad VALUE")?;
                pointer.axis(now_ms(), Axis::VerticalScroll, value);
                pointer.frame();
            }
            "wait" => {
                let ms: u64 = first
                    .ok_or("wait needs MS")?
                    .parse()
                    .map_err(|_| "bad MS")?;
                std::thread::sleep(Duration::from_millis(ms));
            }
            other => return Err(format!("unknown command {other:?}")),
        }
        connection
            .flush()
            .map_err(|e| format!("cannot send to the compositor: {e}"))
    }
}
