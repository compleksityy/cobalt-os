# Session host

The session host puts the Cobalt OS shell on a Wayland screen and turns input
into desktop behaviour. It is `desktop/session-host`, built from the portable
crates and a thin GTK 4 layer-shell backend.

## Parts

```text
+---------------------------------------------------------------+
| cobalt-session (binary)                                        |
|   settings file, application catalog, screen size, GTK main loop|
+---------------------------------------------------------------+
| session::Session                                                |
|   lifecycle, input routing, dirty surfaces, motion, settings    |
+----------------+----------------+----------------+--------------+
| render::Scene  | launcher state | apps::Catalog  | input        |
| one surface    | open/search/   | real .desktop  | pointer, key |
| at a time      | select/launch  | entries        | hit testing  |
+----------------+----------------+----------------+--------------+
| host::SurfaceHost  ->  HeadlessHost (PNG, tests, preview)      |
|                    ->  gtk::GtkHost (live Wayland)              |
|                        surfaces, input, render, frame, session  |
+---------------------------------------------------------------+
| system-wayland: role, layer, anchors, margins, exclusive zone  |
| shell + system-ui: the actual pixels                           |
+---------------------------------------------------------------+
```

Nothing in `session`, `render`, `launcher`, `apps` or `input` mentions Wayland,
GTK or a compositor name. That is what makes the desktop testable on any machine
and what makes a second backend possible.

The GTK host is split by responsibility:

| Module | Owns |
|---|---|
| `gtk/mod.rs` | `Runtime`, `GtkHost`, layer/keyboard mapping, output geometry |
| `gtk/surfaces.rs` | window creation, layer-shell properties, surface updates |
| `gtk/input.rs` | pointer button and key mapping, event controllers |
| `gtk/render.rs` | cairo surface creation and device-pixel painting |
| `gtk/frame.rs` | the 16 ms timer, input queue, settings, clock, scale, drawing |
| `gtk/session.rs` | GTK start, control channel, application activation, shutdown |

None of the other crates depend on these modules.

## Session startup

1. `cobalt-session` parses its arguments and reads the settings file
   (`$XDG_CONFIG_HOME/cobalt-os/settings.toml`). A missing file gives defaults; a
   corrupt file gives defaults and a message. Nothing stops the user from logging
   in because of a bad settings file.
2. It builds the application catalog from the XDG application directories. Only
   entries with a real command are marked launchable.
3. On Linux it reads the first monitor from GDK: the logical size and the
   fractional `scale` property. `--width`, `--height` and `--scale` override it.
   Without them the session follows the output once a second, so a scale or
   resolution change reaches the desktop without a restart. It also starts in
   GTK's dark or light preference instead of flashing the default. A
   desktop-portal colour scheme is not tested.
4. It creates the host. On Linux that is `GtkHost`; anywhere else, or with
   `--headless`, it is `HeadlessHost`.
5. `Session::start` asks the host for the compositor capabilities. Without
   `zwlr_layer_shell_v1` the session stops with a reason instead of drawing into
   nothing.
6. `system-wayland::surface_specs` turns the shell layout into one surface plan
   per component. The host creates them.
7. Every surface is marked dirty, drawn once and presented.

## Surface management

| Role | Layer | Anchors | Keyboard | Exclusive zone |
|---|---|---|---|---|
| Wallpaper | background | all four | none | 0 |
| Widget | bottom | top-left | none | -1 |
| Notification | overlay | top-left | none | -1 |
| Panel | top | both ends of the long axis, plus its own edge | none | the panel thickness, 0 when auto-hidden |
| Dock | top | the nearest edge of its rectangle | none | 0 |
| Launcher | overlay | all four | exclusive | 0 |

Rules the plan follows:

- A surface exists only when it has something to show. A hidden dock, a smaller
  screen without room for the notification card, and a closed launcher create no
  surface at all.
- A panel reserves space at its edge, so windows do not sit under it. An
  auto-hidden panel reserves nothing.
- The launcher takes the keyboard exclusively while it is open, so typing goes to
  the search field and not to an application behind it.
- When a surface's geometry changes, the session destroys and recreates it rather
  than remapping it (KWin layer-shell bug 503121).
- An anchored margin counts from the edge of the usable area, and the panel's
  exclusive zone moves that edge. A dock near the bottom is therefore anchored to
  the bottom, not to the top with a large margin; otherwise it would sit a panel's
  height too low.

## Rendering flow

Each surface is drawn on its own canvas:

1. The canvas is the size of the surface, with the drawing origin moved to the
   surface position (`Canvas::set_origin`).
2. The wallpaper slice under that surface is drawn on it.
3. The component is painted with the shared design system: glass, blur over the
   real backdrop, hairline border, highlight, Geist text, Lucide icons.

That is how a translucent panel gets real frosted glass: the blur is applied to
the pixels that are actually behind it, not to an empty buffer. It also means the
renderer needs no compositor cooperation and stays testable to the pixel.

A 90 px blur of a full-screen wallpaper is the most expensive thing the renderer
does, and every surface needs the same result. `render::WallpaperCache` builds the
blurred wallpaper once per theme, dark/light mode, screen size, scale and blur
setting. Each surface then copies its own rectangle out of the cached canvas with
`Canvas::copy_region`. A cache hit is counted in `perf.wallpaper_reuses`; a rebuild
in `perf.wallpaper_builds`. The headless report exposes the cache size as
`wallpaper_cache_bytes`. A reduced-transparency session skips the 90 px blur, so
the cache stores the unblurred wallpaper.

A surface is only redrawn when it is dirty. Input, a settings change, a clock
minute and an animation step mark the surfaces they touch. `Session::render`
returns how many surfaces it drew, so "unchanged surfaces are not redrawn" is a
test, not a claim.

### Device pixels and scale

The layout stays in logical pixels. `Canvas::with_scale` allocates a pixmap at
`width * scale` by `height * scale`, scales every shape through one tiny-skia
transform, and rasterises text and icons at the device size. `SurfaceImage` keeps
the device width and height, so the host does not have to guess. The GTK draw
function maps the buffer to the widget's allocated logical rectangle
(`logical / buffer`), because GTK's cairo context is already in logical units.
GTK and the compositor apply the output scale after that, so one buffer pixel
reaches one device pixel and one-pixel protocol rounding does not shift the
image.

The wallpaper cache is keyed on the scale as well as the palette, screen size and
blur setting. A scale change rebuilds it. At 1600 x 900 and scale 2 the cache is
still 5.76 MB, because the logical screen is 800 x 450 and the buffer is
1600 x 900.

On KWin 6.6.7, a 1600 x 900 virtual output at 1.25, 1.5, 1.75 and 2.0 reported
logical sizes 1280 x 720, 1067 x 600, 914 x 514 and 800 x 450. The wallpaper
buffer was 1600 x 900, 1601 x 900, 1600 x 900 and 1600 x 900. KWin's 175% output
has an effective scale of 1.7509727 because 900 device pixels over 514 logical
pixels is not exactly 1.75; mapping the whole buffer to the allocated rectangle
keeps the pixel grid exact. The image's KWin 6.8.4 produced 1600 x 900 surfaces
and buffers at scale 1 with `ready in 327 ms`.

KWin's screenshot plugin needs EGL. This development machine has no accessible
DRM node, so KWin uses QPainter and returns `Error.Cancelled` for ScreenShot2.
The scale evidence above is from the session log, not captured pixels. Sway's
screenshots in `out/live/` are real captures.

Per-monitor layout is not implemented: only the first monitor is used.

## Input handling

Pointer and key events are plain data (`input::PointerEvent`, `input::KeyEvent`).
The GTK backend converts `GestureClick`, `EventControllerMotion`,
`EventControllerScroll` and `EventControllerKey` events into them and pushes them
into a queue; a 16 ms timer drains the queue, applies the events, ticks the
animations and draws. `GestureClick` accepts every pointer button, not only the
primary, so the session's right-click path is reachable.

On a wlroots compositor, `cobalt-input-probe` creates a
`zwlr_virtual_pointer_v1` device and keeps it alive while it reads commands. The
compositor adds a pointer to the seat, GTK binds it and the normal event path runs.
This is how pointer input was verified on headless sway; it is a virtual device,
not a physical mouse (known issue 7). `COBALT_LOG_INPUT=1` prints each event and
the action it produced; `COBALT_LOG_PERF=1` prints the counters every 300 frames.

- **Hit testing** goes launcher first (search field, tiles, then the backdrop),
  then panel items, dock icons, notification and widget. It uses the same
  `launcher_regions` the painter uses, so a click lands on the tile that was
  drawn.
- **Hover** is tracked per target and redraws only the surface it belongs to.
- **Double click** is a second left press on the same target within 400 ms and
  6 px.
- **Keyboard**: Super toggles the launcher, Escape closes it, Enter or Space
  activates the selection, Tab moves between the search field and the results,
  arrow keys move by one item or one row, Home and End jump, Backspace and
  printable characters edit the query, and typing returns focus to the search
  field.
- **Robustness**: a release without a press, a leave event, a surface that was
  destroyed, and hundreds of repeated clicks are all handled without panicking
  (there are tests for each).

## The control channel

A layer-shell panel never gets keyboard focus, so it cannot receive a global
shortcut such as Super+D. The compositor owns global shortcuts, so it runs the
session binary with a command:

```sh
cobalt-session --toggle   # open the launcher, or close it
cobalt-session --quit     # stop the session
```

The running session listens on `$XDG_RUNTIME_DIR/cobalt-session.sock`, created
with mode 0600. The socket carries one word and a one-word answer. It needs no
D-Bus service and no privilege. A missing or empty `XDG_RUNTIME_DIR` is refused
rather than falling back to a shared `/tmp`, because another user could take the
well-known name first. `Control::Toggle` reaches the frame timer, which calls the
same `Session::toggle_launcher` that the Super key uses. A socket left behind by
a session that stopped badly is removed at the next start, and the socket is
deleted on a clean exit. If the compositor dies, GTK exits without running
destructors and the socket stays on disk; the next start removes the socket that
does not answer and binds its own (verified, known issue 27).

## Configuration propagation

The settings file is the only channel.

```text
Appearance (GTK)  --writes-->  settings.toml  --mtime poll-->  Session::apply_settings
                                                              -> theme tokens
                                                              -> layout + surface plan
                                                              -> dirty surfaces -> redraw
```

- `ConfigWatcher` polls the file's modification time and length four times a
  second. No inotify handle, no D-Bus service, no second settings file.
- `apply_settings` clamps the values, rebuilds the theme and the layout, recreates
  only the surfaces whose geometry changed, and marks the rest dirty. The desktop
  changes while the Appearance window is still open.
- Applying identical settings does nothing, so a touch of an unrelated file does
  not cost a repaint.

## Compositor requirements

- A Wayland session (`WAYLAND_DISPLAY` or `XDG_SESSION_TYPE=wayland`).
- `zwlr_layer_shell_v1` offered by the compositor.
- GTK 4.14 or newer and libgtk4-layer-shell 1.0 or newer at runtime.
- On Fedora 45: `dnf install gtk4 libadwaita gtk4-layer-shell` for the runtime and
  `gtk4-devel libadwaita-devel gtk4-layer-shell-devel` to build.
- KWin 6.8.4 from the image and KWin 6.6.7 on Ubuntu both provide these; SDDM's
  Wayland session hand-off has not been tested.

The host asks `libgtk4-layer-shell` whether the protocol is available; GTK does
not expose the Wayland registry, so the session cannot list the missing globals
individually. `system-wayland` does that check properly for any other backend.

## Current limitations

1. The GTK host was built and run on Ubuntu 26.04 with sway 1.11 and KWin 6.6.7,
   and inside the Fedora 45 image with KWin 6.8.4 (virtual output, software
   rendering). The image has not been booted and SDDM has not started the
   session. Pointer and keyboard input were verified through compositor virtual
   devices on sway, not hardware or KWin. See `docs/known-issues.md`.
2. Fractional scales 1.25, 1.5, 1.75 and 2.0 are implemented and measured on
   KWin, as is 1.0. Per-monitor layout is not implemented; only the first monitor
   is used. KWin screenshots are blocked by its EGL requirement on this machine.
3. The dock's auto-hide is a setting that the layout honours as "reserve no
   space"; it does not slide in when the pointer touches the edge.
4. The wallpaper is generated by the renderer. A photographic wallpaper cannot be
   sampled behind the glass yet.
5. Only the newest notification is shown. There is no D-Bus notification server
   yet; the session shows its own notifications.
6. Animations exist for the launcher only.
7. The global shortcut belongs to the compositor. The session only offers the
   `--toggle` and `--quit` commands and does not install a binding itself.
8. A compositor disconnect leaves the control socket until the next start.
