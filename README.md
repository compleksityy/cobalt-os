# cmplx-os

An open-source, gaming-focused Linux operating system built on Fedora.
All original software in this repository is written in Rust.

> **Status: early development (0.1).**
> This repository does not boot yet. Today it contains the Rust workspace,
> the shared design system, the settings and motion engines, the hardware
> reader, the Lucide icon set, a software renderer for glass surfaces, and a
> desktop shell prototype that draws its panel, dock and launcher to PNG files.
> See [Status](#status-today) for the exact list of what runs.

## What this project is

- A Fedora-based, image-based operating system (Fedora bootc) for gaming.
- A desktop experience of its own, not a theme on top of another desktop.
- A graphical settings system with deep customisation and no terminal needed.
- A Rust software stack, released under Apache-2.0.
- Public development: code, architecture, build steps, decisions and known gaps.

## What this project is not

- It is not a custom kernel, package manager or display server.
- It does not claim that every Windows game runs.
- It has no telemetry and no accounts. Nothing is collected.

## Status today

| Part | State |
|---|---|
| Cargo workspace, lints, CI | Works: format, clippy, 72 tests, release build |
| Design tokens, palettes, glass presets (`system-theme`) | Works, tested |
| Settings model, validation, atomic save (`system-config`) | Works, tested |
| Motion engine, reduced motion (`system-anim`) | Works, tested |
| Hardware and system readings (`system-core`) | Works on Linux, tested parsers |
| Lucide icon set, embedded and rasterised (`system-icons`) | Works, tested |
| Glass renderer: blur, tint, border, highlight, type (`system-ui`) | Works, tested |
| Desktop shell prototype: panel, dock, launcher, notification (`desktop/shell`) | Works, renders PNG |
| Welcome prototype (`applications/welcome`) | Works, renders PNG |
| GTK4 window shell and real session integration | Not started |
| Fedora bootc image definition | Written, not built here |
| Steam, Proton, Gamescope, MangoHud integration | Not started |
| ArtCraft integration | Manifest written, not tested |

The renderer and the applications are separate on purpose: the drawing code
runs on any platform, so it is testable on a developer machine without a Linux
session. The session host (GTK4) plugs into it on Fedora.

## Quick start

```sh
# Build and run every test
cargo test --workspace

# Draw the desktop shell prototype (1920x1080) to out/
cargo run -p shell -- --out out/desktop.png

# Try a glass preset and an accent colour
cargo run -p shell -- --out out/desktop-clear.png --preset clear --accent "#35C98A"

# Light mode, high DPI
cargo run -p shell -- --mode light --scale 2 --out out/desktop-light.png

# Draw the Welcome screen
cargo run -p welcome -- --out out/welcome.png

# Machine-readable layout for tests and debugging
cargo run -p shell -- --json out/layout.json
```

The PNG files are the real output of the design system. There is no mockup.

## Repository layout

```
libraries/     Shared Rust libraries: tokens, settings, motion, icons, renderer, hardware
desktop/shell/ Panel, dock, launcher, notifications (session shell)
applications/  Welcome, and later Settings, Appearance, Software, Updates, Hardware, Gaming
os/            Fedora bootc image definition, systemd units, sysusers, installer config
assets/        Lucide icons, Geist fonts, wallpapers, animations, themes
docs/          Architecture, decisions, build steps, roadmap, known issues, licences
packaging/     Third-party packaging: ArtCraft, Flatpak metadata
scripts/       Build and check helpers
```

## Documentation

- [Architecture](docs/architecture/overview.md)
- [Decisions and why](docs/architecture/decisions.md)
- [Installation](docs/installation.md)
- [Development and build steps](docs/development.md)
- [Roadmap](docs/roadmap.md)
- [Known issues](docs/known-issues.md)
- [Release notes](docs/release-notes/0.1.0.md)
- [Third-party licences](docs/third-party.md)
- [Security policy](SECURITY.md)

## Licensing

Original code: Apache-2.0, see [LICENSE](LICENSE).
Bundled assets keep their own licences:

- Lucide icons: ISC, `assets/icons/lucide/LICENSE`.
- Geist fonts: SIL Open Font License 1.1, `assets/fonts/OFL.txt`.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md). By taking part you agree to the
[Code of Conduct](CODE_OF_CONDUCT.md).

The project name is `cmplx-os`. Distribution branding is deliberately absent
from application names: the applications are Settings, Appearance, Software,
Updates, Hardware, Gaming, Files, Terminal and Welcome.
