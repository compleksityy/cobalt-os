# Third-party inventory

Original code in this repository is Apache-2.0. The components below keep their
own licences. Check this file before adding a dependency.

## Rust dependencies

| Crate | Licence | Used by | Why |
|---|---|---|---|
| serde | MIT OR Apache-2.0 | all | Serialisation of tokens and settings |
| serde_json | MIT OR Apache-2.0 | shell | Layout export for tests |
| toml | MIT OR Apache-2.0 | system-config | Human-readable settings file |
| thiserror | MIT OR Apache-2.0 | theme, config | Typed errors |
| tiny-skia | BSD-3-Clause | icons, ui | CPU rasterisation |
| resvg / usvg | MPL-2.0 | system-icons | SVG rasterisation for Lucide icons |
| ab_glyph | Apache-2.0 OR MIT | system-ui | Font parsing and glyph rendering |
| gtk4 | MIT | session-host, appearance (Linux only) | Windows, input and the GTK main loop |
| libadwaita | MIT | appearance (Linux only) | Preferences rows, header bar, colour scheme |
| gtk4-layer-shell | MIT | session-host (Linux only) | Layer-shell surfaces for the panel, dock and launcher |
| wayland-client | MIT | session-host (Linux only, test tool) | `cobalt-input-probe` injects pointer input through the wlroots virtual pointer protocol |
| wayland-protocols-wlr | MIT | session-host (Linux only, test tool) | Generated client bindings for `zwlr_virtual_pointer_v1` |
| tempfile | MIT OR Apache-2.0 | dev only | Temporary directories in tests |

`gtk4`, `libadwaita` and `gtk4-layer-shell` are Rust bindings. They are linked
against the C libraries GTK 4 (LGPL-2.1-or-later), libadwaita
(LGPL-2.1-or-later AND MIT) and libgtk4-layer-shell (MIT), which Fedora provides
as separate packages. Linking against LGPL libraries is allowed; the C libraries
are not modified and not statically bundled.

MPL-2.0 is file-level copyleft. `resvg` and `usvg` are used as unmodified
dependencies, which the licence allows. If either file is ever modified, the
modified file must be published under MPL-2.0.

## Assets

| Asset | Licence | Location |
|---|---|---|
| Lucide icons | ISC | `assets/icons/lucide/` (LICENSE included) |
| Geist Sans | SIL Open Font License 1.1 | `assets/fonts/` (OFL.txt included) |

Both licences allow redistribution inside a product. Font names must not be used
to endorse this project; the OFL reserved font name rules apply.

## Upstream operating system components

Fedora Linux, systemd, Wayland, the Wayland protocols, PipeWire,
NetworkManager, D-Bus, Polkit, Flatpak, Podman, Mesa, the Linux kernel, Steam,
Proton, Gamescope, MangoHud, GameMode, Wine, DXVK and VKD3D-Proton are not part of
this repository. They are
installed from their own distribution channels and keep their own licences.

We do not redistribute proprietary binaries. NVIDIA's proprietary driver is
installed by the user or by the documented driver step, not shipped here.

## ArtCraft

The Craft Apps and the ArtCraft Launcher are third-party software by ArtCraft.
They are installed from the official Flatpak OCI remote, not repackaged. Each
application states its own licence on its GitHub repository. See
`packaging/artcraft.md`.

## Checking this list

```sh
cargo tree                     # every crate in the graph
cargo install cargo-license && cargo license
```

Review the output before a release and add any new licence to this table.
