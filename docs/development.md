# Development

## Requirements

- Rust stable (see `rust-toolchain.toml`). `rustup` installs the right version.
- A C toolchain, for the crates that build C code.
- `cargo`, `rustfmt` and `clippy`.
- For the live desktop only: GTK 4, libadwaita and libgtk4-layer-shell development
  files, on Linux.
- For the image only: `podman` on a Fedora host.

## Verified Linux environment

The live desktop was built and run on **Ubuntu 26.04.1 LTS inside WSL2** (16
cores, 15 GiB). It is not Fedora, and the Fedora package list below stays
unverified. What was installed with `apt`:

```sh
sudo apt install -y \
    build-essential pkg-config \
    libgtk-4-dev libadwaita-1-dev libgtk4-layer-shell-dev \
    libwayland-dev wayland-protocols \
    sway grim wtype wlrctl foot jq dbus-x11
```

Versions measured: GTK 4.22.4, libadwaita 1.9.1, libgtk4-layer-shell 1.3.0,
sway 1.11. The Rust toolchain was `1.100.1` from `rustup`.

### A headless sway session

WSL2 has no GPU session and no input devices, so the test session used sway's
headless backend with software rendering:

```sh
cat > ~/sway-test.conf <<'EOF'
output HEADLESS-1 resolution 1600x900 bg #0b0f14 solid_color
EOF

WLR_BACKENDS=headless WLR_RENDERER=pixman \
WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 \
    sway --config ~/sway-test.conf &

# WSLg already owns wayland-0, so take the newest socket sway created
WAYLAND_DISPLAY=$(basename "$(ls -t /run/user/1000/wayland-* | grep -v lock | head -1)")
GSK_RENDERER=cairo cobalt-session --width 1600 --height 900 &

grim shot.png                      # a real capture of the compositor output
wtype -s 300 'term'                # keyboard input (see the delay note below)
cobalt-session --toggle            # control socket: open the launcher
```

Notes from the run:

- `wtype` creates a new virtual keyboard for each call. The first key of a call
  can be dropped before sway routes it, so give it `-s 300` (start delay).
- `wlrctl pointer motion` connected but delivered no events to the session. The
  seat reports `capabilities: 0` with no devices, because the headless backend
  has none. Pointer input on a live surface is therefore unverified.
- `GSK_RENDERER=cairo` keeps GTK on the same software path as the shell
  renderer; without it GTK tries GL and fails in the headless backend.

## Fedora development environment

The Fedora steps below are the target, not a verified recipe: no Fedora machine
was available for this stage.

```sh
# Fedora 45, as a normal user
sudo dnf install -y \
    gcc gcc-c++ make pkgconf-pkg-config \
    gtk4-devel libadwaita-devel gtk4-layer-shell-devel \
    wayland-devel wayland-protocols-devel \
    dbus-devel mesa-dri-drivers mesa-vulkan-drivers \
    fontconfig

# Rust from rustup, not the distribution package
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup toolchain install stable --component rustfmt,clippy

# Fonts and icons used by the renderer are already in the repository
cargo test --workspace
```

Package names were checked against the Fedora 45 repositories:

| Package | Version in Fedora 45 | Licence | Needed for |
|---|---|---|---|
| `gtk4` / `gtk4-devel` | 4.x | LGPL-2.1-or-later | windows and the shell host |
| `libadwaita` / `libadwaita-devel` | 1.10.0 | LGPL-2.1-or-later AND MIT | the Appearance application |
| `gtk4-layer-shell` / `gtk4-layer-shell-devel` | 1.3.0 | MIT | panel, dock, launcher surfaces |
| `wayland-devel`, `wayland-protocols-devel` | Fedora default | MIT | GTK's Wayland backend, protocol headers |
| `dbus-devel` | Fedora default | AFL-2.1 OR GPL-2.0-or-later | future notification and settings services |
| `mesa-dri-drivers`, `mesa-vulkan-drivers` | Fedora default | MIT | desktop rendering, games |

### Which Rust crates talk to what

| Crate | Version | Used by | Licence |
|---|---|---|---|
| `gtk4` | 0.11 | `session-host`, `appearance` (Linux only) | MIT |
| `libadwaita` | 0.9 | `appearance` (Linux only) | MIT |
| `gtk4-layer-shell` | 0.9 | `session-host` (Linux only) | MIT |

These three are declared under `[target.'cfg(target_os = "linux")'.dependencies]`,
so every other platform still builds and tests the portable code.

> **Status:** the package names were checked against the Fedora 45 index, but this
> list was not run on Fedora. The GTK code was compiled and run on Ubuntu 26.04
> instead; see "Verified Linux environment" above. `docs/known-issues.md` item 1
> lists what that does and does not prove.

## Build and test

```sh
cargo build --workspace
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

`scripts/check.sh` runs all four in order and stops at the first failure.

## Run the desktop session

On a Wayland session with layer-shell support (KWin, sway, Hyprland, labwc,
river, Wayfire):

```sh
cargo run -p session-host --bin cobalt-session
```

What it does: creates the wallpaper, widget, notification, panel and dock
surfaces, redraws them when the settings change, and opens the launcher when the
compositor runs `cobalt-session --toggle`. Super also toggles the launcher while
it holds the keyboard, but a panel cannot receive a global shortcut on its own.

A layer-shell panel cannot receive a global shortcut: only the focused client
gets key events, and the panel is not focused. The compositor owns the shortcut
and calls the session:

```sh
cobalt-session --toggle   # open the launcher, or close it
cobalt-session --quit     # stop the session
```

The session listens on `$XDG_RUNTIME_DIR/cobalt-session.sock` with mode 0600 and
answers `ok`. In sway:

```text
bindsym $mod+d exec cobalt-session --toggle
```

Below the surface:

```sh
# Refuse with a reason on a compositor without layer shell
WAYLAND_DISPLAY= XDG_SESSION_TYPE=x11 cargo run -p session-host --bin cobalt-session
```

## Draw the desktop without a compositor

```sh
cargo run -p session-host --bin cobalt-session -- --headless --out out/session
cargo run -p session-host --bin cobalt-session -- --headless --demo-apps --out out/session
```

`--headless` renders each surface to a PNG, feeds a short scripted interaction and
writes `report.json` with the surface plan, the theme and the measured timings.
`--demo-apps` builds a temporary application catalog from desktop files that point
at the session binary, so the launcher has real, launchable entries without
pretending an application is installed.

This mode is a review and test tool. It is not proof that a Wayland session works.

## Run the shell preview

```sh
cargo run -p shell -- --out out/desktop.png --launcher-out out/launcher.png
cargo run -p welcome -- --out out/welcome.png
```

Options for `desktop-shell`:

| Flag | Meaning |
|---|---|
| `--out FILE` | Desktop PNG (default `out/desktop.png`) |
| `--launcher-out FILE` | Launcher PNG |
| `--json FILE` | Layout rectangles as JSON, for tests and debugging |
| `--width N`, `--height N` | Canvas size in logical pixels |
| `--scale N` | Device pixel ratio |
| `--preset NAME` | `default`, `clear`, `frosted`, `dark`, `blue`, `minimal` |
| `--accent #RRGGBB` | Accent colour |
| `--mode light\|dark\|auto` | Appearance mode |
| `--settings FILE` | Read settings from a specific file instead of the default |

The renderer is deterministic. The same settings produce the same pixels, which
is why tests can compare images.

## Appearance application

```sh
cargo run -p appearance              # the GTK window, on Linux
cargo run -p appearance -- --print   # every section and control, any platform
```

`--print` proves the model loads without a display. Every control in the window
writes a settings field the desktop reads; a test walks all of them and fails if
one changes nothing.

## Settings file

`$XDG_CONFIG_HOME/cobalt-os/settings.toml`, or `~/.config/cobalt-os/settings.toml`.
Values outside their range are clamped on read, so a hand edit cannot break the
desktop. A file that is not valid TOML is ignored and defaults are used. The
schema version is 2; version 1 files still load, because every section has a
default.

## Measured performance

These numbers come from the headless renderer in release mode on a Windows
developer machine (16 logical cores, 1920 x 1080 logical screen, scale 1.0). They
measure the renderer and the session logic, not a Wayland compositor.

| Measurement | Value | How |
|---|---|---|
| First draw of five surfaces | 237.9 ms | quiet `Instant` around the first `Session::render` |
| Wallpaper surface (full screen, 90 px blur) | ~200 ms of that | the dominant cost |
| Panel, dock, widget, notification | ~4 ms each | per-surface render time |
| Launcher surface (full screen, dim + card) | ~30 ms | measured in the release preview |
| One scripted input step (7 events) | 67 µs total | `PerfCounters::input_time_us` |
| Surface memory | 9.0 MB | one RGBA copy per surface |
| Re-render of an unchanged frame | 0 surfaces, 0 presents | `Session::render` returns 0 |

The wallpaper blur is the bottleneck: the renderer blurs the whole output at
startup. The next step is to cache the blurred wallpaper and only re-blur when the
theme or the screen size changes. There is no GPU path yet, and this stage does
not add one (ADR-0003).

## Adding an icon

1. Download the official file from the Lucide repository into
   `assets/icons/lucide/`.
2. Add its name to the `icons![]` list in `libraries/system-icons/src/lib.rs`.
3. Use it with `canvas.icon("name", rect, colour)`.

Do not edit the SVG. Lucide licence and attribution stay in
`assets/icons/lucide/LICENSE`.

## Adding a colour or a token

Tokens live only in `libraries/system-theme`. Add the field to `Palette`, set it
in both `Palette::dark()` and `Palette::light()`, and use it through
`theme.palette`. Never write a colour literal in an application.

## Adding a control to Appearance

1. Add the field use to `AppearanceModel::apply` in
   `applications/appearance/src/lib.rs`.
2. Add the control to the matching section in `rebuild`.
3. Run `cargo test -p appearance`. `every_control_changes_the_settings` walks every
   control and fails if one does not reach the settings.

## Building the image

```sh
podman build -f os/image/Containerfile -t cobalt-os:dev .
podman run --rm cobalt-os:dev bootc container lint
```

This has not been run. See `docs/known-issues.md`.

## Commit style

Present tense, short subject line, then why the change exists. Keep the tree
buildable. Run `scripts/check.sh` before you commit.
