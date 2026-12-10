# Architecture

## Layers

```text
+---------------------------------------------------------------+
| Applications: Settings, Appearance, Software, Updates,         |
| Hardware, Gaming, Welcome, Files, Terminal                      |
|   Rust. GTK4 + libadwaita for windows. Shared design system.    |
+---------------------------------------------------------------+
| Session host: surfaces, input, lifecycle, settings reload       |
|   Rust. Layer-shell surfaces. GTK4 + libgtk4-layer-shell.       |
+---------------------------------------------------------------+
| Desktop shell: panel, dock, launcher, notifications, widgets     |
|   Rust. Draws with system-ui, one surface at a time.            |
+---------------------------------------------------------------+
| Libraries: system-theme, system-config, system-anim,            |
| system-icons, system-ui, system-core, system-wayland            |
+---------------------------------------------------------------+
| Services: one D-Bus daemon per responsibility (planned)         |
|   Rust. Polkit for privileged actions.                          |
+---------------------------------------------------------------+
| Platform: Fedora bootc image, systemd, Wayland, PipeWire,       |
| NetworkManager, D-Bus, Polkit, Flatpak, Podman, Mesa            |
+---------------------------------------------------------------+
```

## Rules

1. Original software is Rust. Shell scripts only for build and boot glue.
2. Applications read every colour, radius and duration from `system-theme`.
   A hardcoded colour in an application is a bug.
3. A reading that the kernel does not provide is reported as unavailable with
   a reason. The UI never shows a guessed number as a measurement.
4. Privileged work goes through Polkit and a small, named D-Bus call. No
   application can run arbitrary commands as root.
5. The base image is immutable. Applications come from Flatpak. System changes
   come from a new deployment.
6. Every effect can be turned off. Reduced motion and reduce transparency win
   over decorative settings.
7. The renderer, the layout, the input rules and the surface plan never mention a
   compositor. Only a host module does.

## Libraries

### `system-theme`

Design tokens: colour palette, light and dark modes, accent colours, glass
parameters, six glass presets, type tokens, corner radius and spacing.
It also has WCAG contrast helpers, so a test can prove the body text is
readable.

### `system-config`

The settings model and its file. One TOML document at
`$XDG_CONFIG_HOME/cobalt-os/settings.toml`, schema version 2. Every read passes
through `Settings::clamped()`, so a bad hand edit cannot reach a renderer. Saves
are atomic: write `settings.toml.tmp`, then rename. A corrupt file is not fatal;
the user gets defaults instead of a broken session.

Accessibility overrides live here too: `text_scale` writes into the type tokens,
`reduce_transparency` removes glass, and `reduced_motion` wins over the motion
section.

### `system-anim`

Easing curves, a damped spring, animation state and the policy that turns motion
off: `MotionSettings::duration()` returns `None` when a category is disabled or
reduced motion is on. Callers must work with `None`. The session uses it for the
launcher.

### `system-icons`

The official Lucide SVGs, embedded in the binary so the desktop works offline.
`currentColor` is replaced with the requested token colour, then the SVG is
rasterised with `resvg`. Icons are ISC licensed; the licence file ships with the
assets.

### `system-ui`

A CPU renderer for surfaces. Draws rounded rectangles, gaussian-like blur
(three box passes), glass fills, hairline borders, top highlights, drop shadows,
Geist text and Lucide icons into an RGBA pixmap.

Blur is a three-pass box blur, which approximates a gaussian well enough for a
desktop surface at a fraction of the cost. The renderer is not a compositor: it
takes a scene and gives pixels. It can move its drawing origin, which is how one
component is drawn on a small surface canvas with the wallpaper that sits under
it.

### `system-core`

Hardware and system information. On Linux it reads `/proc` and `/sys`: CPU model
and core count, memory, CPU time counters for a usage delta, thermal zones, DRM
cards with vendor and driver, and block devices. It also formats UTC time and
dates for the panel.

The GPU model name is reported as unavailable, because that needs a PCI ID
database that is not bundled yet. This is a known gap, not a hidden guess.

### `system-wayland`

The surface plan and the capability check, with no Wayland calls in it. It maps
the shell layout to layer-shell surfaces (role, layer, anchors, margins,
exclusive zone, keyboard mode), reads a list of registry globals and reports which
required protocol is missing, and checks the session environment. See
[session-host.md](session-host.md).

## Session host

`desktop/session-host` owns the desktop lifecycle: it creates the surfaces, routes
pointer and key events, redraws only what changed, applies settings changes and
shuts down cleanly. Its full design is in [session-host.md](session-host.md).

## Compositor

The shell uses `zwlr_layer_shell_v1`, which KWin, sway, Hyprland, labwc, river,
Wayfire and COSMIC implement. Mutter does not, so GNOME is not a supported
session. The comparison and the measurements that are still missing are in
[ADR-0008](../decisions/ADR-0008-compositor-evaluation.md). No custom compositor
is written in this stage.

## Planned split, now real

The shell is split into four parts:

1. **Model.** Settings, applications, notifications, clock. Portable.
2. **Layout.** Turns the model into rectangles and hit regions. Portable,
   testable, no graphics needed.
3. **Draw.** `system-ui` draws one surface at a time.
4. **Host.** A GTK 4 layer-shell backend sends the pixels to the compositor and
   delivers input. `HeadlessHost` replaces it in tests and previews.

Parts 1-3 are tested on any platform. Part 4 exists in two implementations:
`HeadlessHost` in tests and previews, and the GTK host on sway, KWin and the
built Fedora image. See `docs/known-issues.md`.
