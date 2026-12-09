# Cobalt OS

An open-source, gaming-focused Linux operating system built on Fedora.
All original software in this repository is written in Rust.

> **Status: early development (0.2).**
> This repository does not boot yet. It contains the Rust workspace, the shared
> design system, the settings and motion engines, the hardware reader, the Lucide
> icon set, a software renderer for glass surfaces, a desktop shell, a Wayland
> session host, and the first GTK 4 application, Appearance.
> See [Status](#status-today) for the exact list of what runs.

## What this project is

- A Fedora-based, image-based operating system (Fedora bootc) for gaming.
- A desktop experience of its own, not a theme on top of another desktop.
- A graphical settings system with deep customisation and no terminal needed.
- A Rust software stack, released under Apache-2.0.
- Public development: code, architecture, build steps, decisions and known gaps.

## What this project is not

- It is not a custom kernel, package manager or display server.
- It is not a custom Wayland compositor yet (see ADR-0008).
- It does not claim that every Windows game runs.
- It has no telemetry and no accounts. Nothing is collected.

## Status today

| Part | State |
|---|---|
| Cargo workspace, lints, CI | Works: format, clippy, 218 tests on Linux and 205 on Windows (the Wayland crate is Linux-only) |
| Design tokens, palettes, glass presets (`system-theme`) | Works, tested |
| Settings model, validation, atomic save (`system-config`) | Works, tested |
| Motion engine, reduced motion (`system-anim`) | Works, tested |
| Hardware and system readings (`system-core`) | Works on Linux, tested parsers |
| Lucide icon set, embedded and rasterised (`system-icons`) | Works, tested |
| Glass renderer: blur, tint, border, highlight, type (`system-ui`) | Works, tested |
| Desktop shell: panel, dock, launcher, notification, widget (`desktop/shell`) | Works, renders PNG |
| Surface plan: roles, layers, anchors, capabilities (`system-wayland`) | Works, tested |
| Session host: lifecycle, input, dirty surfaces, settings reload (`desktop/session-host`) | Core works and is tested; the GTK host runs on sway 1.11 (headless), with pointer and keyboard input verified through compositor virtual devices |
| High-DPI rendering | Device-pixel buffers at whole scale factors; a live 2x output and a scale change were verified on sway |
| Appearance application, first GTK 4 app (`applications/appearance`) | 28 controls; the GTK 4 window was opened from the launcher on sway |
| Welcome prototype (`applications/welcome`) | Works, renders PNG |
| Fedora bootc image definition | Packages checked against Fedora 45; not built (no container runtime on the development machine) |
| Steam, Proton, Gamescope, MangoHud integration | Not started |
| ArtCraft integration | Manifest written, not tested |

The renderer and the applications are separate on purpose: the drawing code runs
on any platform, so it is testable on a developer machine without a Linux session.
The GTK hosts plug into it on Linux.

## Screenshots from a real session

`out/live/` holds screenshots taken with `grim` from a running sway 1.11 session
(headless, 1600 x 900, software rendering) on Ubuntu 26.04.1 LTS in WSL2:

- `28-after-second-session.png` — the launcher still works after a second
  `cobalt-session` was refused the control socket.
- `27-hidpi-launcher.png` — the launcher on a 2x output: 800 x 450 logical
  pixels in a 1600 x 900 physical capture.
- `26-hidpi-2x.png` — the desktop on the 2x output.
- `25-light-live.png` — light theme and an orange accent applied by writing the
  settings file while the session was running.
- `24-right-click-close.png` — the desktop after a right click on the launcher
  backdrop closed it.
- `23-dock-hover.png` — the Files icon hover state.
- `22-query.png` — the launcher filtered by the query `app`.
- `21-launcher-open.png` — the launcher opened by a left click on the panel's
  Activities button.
- `20-panel-hover.png` — the Activities button hover state.
- `19-light-applied.png` — the live desktop in the light theme, changed from the
  settings file while the Appearance window was open.
- `17-launched.png` — the Appearance GTK 4 window, started from the launcher.
- `14-open.png`, `15-typed.png` — the launcher opened with
  `cobalt-session --toggle`, then filtered by typing.
- `04-dock.png` — panel, dock, widget and wallpaper; the dock is filled from the
  real application catalog.

The pointer screenshots were captured while a wlroots virtual pointer and a
virtual keyboard drove the session. WSL2 has no physical input devices; the
compositor delivered the events through its normal seat, pointer and keyboard
path. That proves GTK event delivery, coordinates and hit testing, but not a
physical mouse, KWin, Fedora or a GPU session. `docs/known-issues.md` item 5
states the limit exactly.

These are not renders of a PNG buffer. They are captures of the compositor's
output.

## Quick start

```sh
# Build and run every test
cargo test --workspace

# Draw the desktop shell to out/
cargo run -p shell -- --out out/desktop.png

# Run the desktop session on a Wayland compositor with layer-shell support
cargo run -p session-host --bin cobalt-session

# From another terminal or a compositor shortcut: open or close the launcher
cargo run -p session-host --bin cobalt-session -- --toggle

# Draw every desktop surface without a compositor, with a scripted input pass
cargo run -p session-host --bin cobalt-session -- --headless --demo-apps --out out/session

# The Appearance settings model, on any platform
cargo run -p appearance -- --print
```

## Repository layout

```text
libraries/     Shared Rust libraries: tokens, settings, motion, icons, renderer,
               hardware, and the Wayland surface plan
desktop/shell/ Panel, dock, launcher, notifications, widgets (drawing and layout)
desktop/session-host/ Session host: surfaces, input, lifecycle, settings reload
applications/  Welcome, Appearance, and later Settings, Software, Updates, Hardware, Gaming
os/            Fedora bootc image definition, systemd units, sysusers, installer config
assets/        Lucide icons, Geist fonts, wallpapers, animations, themes
docs/          Architecture, decisions, build steps, roadmap, known issues, licences
packaging/     Third-party packaging: ArtCraft, Flatpak metadata
scripts/       Build and check helpers
```

## Documentation

- [Architecture](docs/architecture/overview.md)
- [Session host](docs/architecture/session-host.md)
- [Decisions and why](docs/architecture/decisions.md)
- [Compositor evaluation (ADR-0008)](docs/decisions/ADR-0008-compositor-evaluation.md)
- [Installation](docs/installation.md)
- [Development and build steps](docs/development.md)
- [Roadmap](docs/roadmap.md)
- [Known issues](docs/known-issues.md)
- [Release notes](docs/release-notes/0.2.0.md)
- [Third-party licences](docs/third-party.md)
- [Security policy](SECURITY.md)

## Licensing

Original code: Apache-2.0, see [LICENSE](LICENSE).
Bundled assets keep their own licences:

- Lucide icons: ISC, `assets/icons/lucide/LICENSE`.
- Geist fonts: SIL Open Font License 1.1, `assets/fonts/OFL.txt`.
- GTK 4, libadwaita and gtk4-layer-shell are LGPL/MIT and are linked, not bundled.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md). By taking part you agree to the
[Code of Conduct](CODE_OF_CONDUCT.md).

The product name is **Cobalt OS**. Application names are plain: Settings,
Appearance, Software, Updates, Hardware, Gaming, Files, Terminal, Welcome. Do not
prefix every window with the operating system name.

The repository is <https://github.com/compleksityy/cobalt-os>.
