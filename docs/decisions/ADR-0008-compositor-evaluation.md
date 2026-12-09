# ADR-0008: Compositor foundation for the Cobalt OS desktop

- Status: accepted for the session host; the compositor question stays open for
  the eventual Cobalt OS session.
- Date: 2026-12-08
- Supersedes: nothing. Extends [ADR-0003](../architecture/decisions.md) (software
  renderer) and closes the "layer-shell surfaces or embedded drawing" question
  left open in `docs/architecture/decisions.md`.

## Context

The shell has to appear on a real Wayland screen as a panel, a dock and a
launcher, with pointer and keyboard input. The shell is not a compositor: it
must not implement window management, output configuration or client state.

Two things need a decision:

1. Which Wayland protocol the shell surfaces use.
2. Which compositor the project tests against first, and what that means for a
   future Cobalt OS session.

## Options considered

### A. Conventional application windows (`xdg_wm_base`)

The panel would be a normal window. It would be moved by the window manager,
appear in the task list, be tiled by the compositor, and lose its position on
every workspace change. A panel is not a window. Rejected.

### B. Layer shell (`zwlr_layer_shell_v1`)

A protocol designed for desktop components: panels, docks, notifications,
wallpapers and launchers. It gives an anchor set, margins, a stacking layer, an
exclusive zone for reserving desktop space, and keyboard interactivity per
surface. This is what swaybar, Waybar, nwg-panel, KDE's own panels (via
LayerShellQt) and KRunner-style launchers use.

Cost: it is a wlroots protocol, not a freedesktop standard, so support is per
compositor. GNOME's Mutter does not implement it.

### C. Draw the whole desktop inside one fullscreen window

One window with the panel, dock and launcher drawn by the CPU renderer, covering
the output. This is simple and works everywhere, but it also covers every
application window: no window can ever be shown. Rejected for a desktop, although
the same code path is useful as the headless preview.

## Chosen protocol

**B, layer shell**, through `libgtk4-layer-shell` and the `gtk4-layer-shell` Rust
crate, with GTK 4 for the window and input plumbing (ADR-0002).

The plan for the surfaces lives in the portable `system-wayland` crate and is
unit-tested without a display: role, layer, anchors, margins, exclusive zone and
keyboard mode. That way a different backend — for example a Smithay client —
reuses the plan.

## Compositor comparison

Facts about protocol support are checked against the protocol's own support table
(wayland.app) and the compositor sources. Everything else is marked.

| Criterion | KWin (Plasma 6) | sway (wlroots) | COSMIC (Smithay) | Mutter (GNOME) |
|---|---|---|---|---|
| `zwlr_layer_shell_v1` | Yes, since Plasma 5.21; implemented in `src/wayland/layershell_v1.cpp` | Yes | Yes | **No** |
| Exclusive zone honoured | Yes | Yes | Yes | n/a |
| Keyboard interactivity on demand / exclusive | Yes | Yes | Yes | n/a |
| Fractional scaling | Yes (`wp_fractional_scale` path in GTK 4.14+) | Yes | Yes | Yes |
| Multi-monitor layer surfaces | Yes, per-output | Yes, per-output | Yes | n/a |
| XWayland for old games | Yes | Yes | Yes | Yes |
| NVIDIA proprietary support | Good, with KWin-specific fixes | Fair | Untested | Good |
| AMD / Intel | Good | Good | Good | Good |
| Input latency | **Not measured here** | **Not measured here** | **Not measured here** | **Not measured here** |
| Documentation | Large | Medium | Medium | Large |
| Maintenance model | KDE release cycle | Small team | System76 release cycle | GNOME release cycle |
| Integration cost for Cobalt OS | Low: it is already a full session | Low: a session must be assembled | High: still young | Blocked: no layer shell |

### Measured results

Measured on sway 1.11, headless backend with the pixman software renderer,
1600 x 900, on Ubuntu 26.04.1 LTS in WSL2 (16 cores). GTK 4.22.4,
libadwaita 1.9.1, libgtk4-layer-shell 1.3.0.

| Fact | Result |
|---|---|
| `zwlr_layer_shell_v1` | Offered; `is_supported()` true |
| Panel exclusive zone | Honoured: windows start below the 34 px panel |
| Layer surfaces created | wallpaper 1600x900 (background), widget 300x190 (bottom), panel 1600x34 and dock 234x68 (top), launcher 1600x900 (overlay) |
| Keyboard focus for the launcher | Works: typing with `wtype` filtered the results, arrow/Home/End moved the selection, Tab moved focus, Enter and Escape worked |
| Pointer input | Works through `cobalt-input-probe`, a `zwlr_virtual_pointer_v1` device: panel hover, launcher click, dock hover/click and right-click close all reached GTK at the expected coordinates |
| High-DPI | A 2x 1600 x 900 output gave 800 x 450 logical surfaces and 1600 x 900 buffers; a live scale change back to 1x recreated every surface |
| Idle CPU and memory | 0.20% to 0.40% of one core and 67,184 to 67,340 KiB RSS at 1600 x 900, software rendering |
| Input latency and GPU frame time | **Not measured**: software rendering only, and the pointer is a virtual device |
| Real screenshots | `out/live/*.png` (`grim`) |

The pointer result is not a physical-mouse result. WSL2 has no input hardware.
The virtual pointer is a real device in the compositor seat and the events take
the normal `wl_pointer` path, but pointer acceleration, a touchpad and
compositor-to-photon latency remain unmeasured.

KWin was not available on the development machine. Its layer-shell support is
recorded above from KDE's own use of the protocol, not from a test. Fedora 45
ships `kwin` 6.8.4 and `/usr/bin/kwin_wayland`; the session file
`os/configs/wayland-sessions/cobalt.desktop` uses `--exit-with-session`, which
exists in that source. Neither was run. Ubuntu 26.04 has a `kwin-wayland` 6.6.7
candidate, but installing a second desktop is a system-level change and a nested
KWin inside WSLg was not attempted. See `docs/known-issues.md`, items 1 to 4.

### Assumptions, stated as assumptions

- KWin's layer-shell implementation is complete enough for a panel, because
  KDE's own panels use the same protocol through LayerShellQt.
- Known KWin layer-shell defect: a surface unmapped and remapped may not receive
  a new configure event (KDE bug 503121, confirmed at Plasma 6.3.4). The session
  host therefore destroys and recreates a surface when its geometry changes
  instead of unmapping it.
- Smithay-based compositors are the realistic long-term route to a Cobalt OS
  session with full control over window rules and gaming behaviour.

## Decision

1. Write the shell against layer shell. Do not write a compositor in this stage.
2. Test on a session running **KWin (Plasma)** first, because it is a complete,
   well-tested session with layer-shell support, XWayland and a software stack the
   gaming target already needs. The first working test used **sway 1.11** instead,
   because no Fedora or KWin machine was available; the KWin result is still
   open and the image's session file targets KWin.
3. Keep the host behind the `SurfaceHost` trait so a Smithay client can replace
   the GTK host later without touching the session, the layout or the renderer.
4. Refuse to start on a compositor without layer shell, with a message that names
   the missing protocol, instead of drawing a panel that no one can see.

## Consequences

- GNOME is not a supported session for Cobalt OS. This is a product decision, not
  an oversight.
- The session depends on `libgtk4-layer-shell`, which is packaged in Fedora 45 as
  `gtk4-layer-shell` and `gtk4-layer-shell-devel` (1.3.0, MIT).
- The compositor's own configuration (window rules, shortcuts, display setup) is
  outside Cobalt OS control until a custom session exists.
- Latency and frame-time claims must be measured on real hardware before any are
  published. This document records none.

## Follow-up work

- Install Fedora 45 with Plasma on the test machine, build the session host and
  repeat this table with measured numbers (input-to-repaint, GPU frame time,
  physical pointer).
- Test the KWin session file and the SDDM Wayland greeter from the image.
- Decide whether the final Cobalt OS session is a configured KWin session or a
  Smithay compositor. That decision needs the measurements above.
