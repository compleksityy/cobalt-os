# Architecture

## Layers

```
+-----------------------------------------------------------+
| Applications: Settings, Appearance, Software, Updates,    |
| Hardware, Gaming, Welcome, Files, Terminal                 |
|   Rust. GTK4 + libadwaita for windows. Shared design system|
+-----------------------------------------------------------+
| Desktop shell: panel, dock, launcher, notifications,       |
| widgets, session integration                               |
|   Rust. Draws with system-ui. Session host to be chosen.    |
+-----------------------------------------------------------+
| Libraries: system-theme, system-config, system-anim,        |
| system-icons, system-ui, system-core                        |
+-----------------------------------------------------------+
| Services: one D-Bus daemon per responsibility (planned)     |
|   Rust. Polkit for privileged actions.                      |
+-----------------------------------------------------------+
| Platform: Fedora bootc image, systemd, Wayland, PipeWire,   |
| NetworkManager, D-Bus, Polkit, Flatpak, Podman, Mesa        |
+-----------------------------------------------------------+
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

## Libraries

### `system-theme`

Design tokens: colour palette, light and dark modes, accent colours, glass
parameters, six glass presets, type tokens, corner radius and spacing.
It also has WCAG contrast helpers, so a test can prove the body text is
readable.

### `system-config`

The settings model and its file. One TOML document at
`$XDG_CONFIG_HOME/cmplx-os/settings.toml`. Every read passes through
`Settings::clamped()`, so a bad hand edit cannot reach a renderer. Saves are
atomic: write `settings.toml.tmp`, then rename. A corrupt file is not fatal; the
user gets defaults instead of a broken session.

Accessibility overrides live here too: `text_scale` writes into the type tokens
and `reduce_transparency` removes glass.

### `system-anim`

Easing curves, a damped spring, animation state and the policy that turns
motion off: `MotionSettings::duration()` returns `None` when a category is
disabled or reduced motion is on. Callers must work with `None`.

### `system-icons`

The official Lucide SVGs, embedded in the binary so the desktop works offline.
`currentColor` is replaced with the requested token colour, then the SVG is
rasterised with `resvg`. Icons are ISC licensed; the licence file ships with the
assets.

### `system-ui`

A CPU renderer for surfaces. Draws rounded rectangles, gaussian-like blur
(three box passes), glass fills, hairline borders, top highlights, drop
shadows, Geist text and Lucide icons into an RGBA pixmap.

Blur is a three-pass box blur, which approximates a gaussian well enough for a
desktop surface at a fraction of the cost. The renderer is not a compositor:
it takes a scene and gives pixels.

### `system-core`

Hardware and system information. On Linux it reads `/proc` and `/sys`:
CPU model and core count, memory, CPU time counters for a usage delta, thermal
zones, DRM cards with vendor and driver, and block devices.

The GPU model name is reported as unavailable, because that needs a PCI ID
database that is not bundled yet. This is a known gap, not a hidden guess.

On other platforms every reading is unavailable with the reason.

## Session plan

The shell is split into three parts:

1. **Model.** Settings, running applications, notifications, clock. Portable.
2. **Layout.** Turns the model into rectangles and hit regions. Portable,
   testable, no graphics needed.
3. **Draw and host.** `system-ui` draws the scene. A host sends it to the
   screen and delivers input.

Today parts 1-3 exist for the headless preview. The host that binds them to a
Wayland session is the next milestone.
