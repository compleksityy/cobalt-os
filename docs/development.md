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
GSK_RENDERER=cairo cobalt-session &        # output size and scale are detected

grim shot.png                      # a real capture of the compositor output
wtype -s 300 'term'                # keyboard input (see the delay note below)
cobalt-session --toggle            # control socket: open the launcher
```

Notes from the run:

- `wtype` creates a new virtual keyboard for each call. The first key of a call
  can be dropped before sway routes it, so give it `-s 300` (start delay).
- The headless seat reports `capabilities: 0` with no devices, and sway's own
  `seat - cursor set` commands do not notify clients. `wlrctl` creates a pointer
  and destroys it too quickly for GTK to bind it. `cobalt-input-probe` keeps a
  `zwlr_virtual_pointer_v1` device alive, so the seat gains a real pointer and GTK
  receives `wl_pointer` events. This is still a virtual device, not a mouse.
- `GSK_RENDERER=cairo` keeps GTK on the same software path as the shell
  renderer; without it GTK tries GL and fails in the headless backend.

### Pointer and keyboard validation

Build the probe and run it while the session is live:

```sh
cargo build -p session-host --bin cobalt-input-probe
./target/debug/cobalt-input-probe
```

It prints `ready` after the compositor has added the pointer, then reads one
command per line:

```text
move 50 17        move to a logical screen position
motion 1 1        move by a relative amount
click left        press and release (left, middle or right)
press right
release right
scroll 1.0
wait 300
quit
```

The probe is a development and CI tool. The image does not install it. It needs a
wlroots compositor (sway, Hyprland, labwc, river, Wayfire); KWin does not offer
`zwlr_virtual_pointer_manager_v1`.

`scripts/live-input-test.sh`, `scripts/live-reliability-test.sh`,
`scripts/live-hidpi-test.sh` and `scripts/live-recovery-test.sh` run the full
checks on a headless sway session and write screenshots under `out/`.

Set `COBALT_LOG_INPUT=1` to log every pointer and key event and the actions it
produced. Set `COBALT_LOG_PERF=1` to log the perf counters every 300 frames.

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
| `gtk4` / `gtk4-devel` | 4.24.2 | LGPL-2.1-or-later | windows and the shell host |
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

## High-DPI

The renderer draws in logical pixels but owns a pixmap at the device scale:
`Canvas::with_scale(1600, 900, 2.0)` allocates 3200 x 1800 pixels, rasterises text
at 2x and maps one border pixel to one device pixel. The GTK host paints the
buffer with the inverse scale so one image pixel reaches one device pixel.

The live session reads the output from GDK. Without `--width`, `--height` or
`--scale`, it follows the compositor: the first monitor's logical geometry and
scale, checked once a second. An explicit flag wins. A scale change rebuilds the
wallpaper cache and redraws at the new device size without restarting. On a 2x
1600 x 900 output the session reported 800 x 450 logical pixels, created
800 x 450 surfaces with 1600 x 900 buffers, and `grim` captured 1600 x 900
physical pixels.

Fractional scaling is not complete: GDK exposes an integer monitor scale, so a
125% or 150% output snaps to a whole factor. Per-monitor layout is also not
implemented; only the first monitor is used.

## Measured performance

### Headless, release build (Windows, 16 logical cores, 1920 x 1080, scale 1.0)

Median of three runs on 9 December 2026. These numbers measure the renderer and
the session logic, not a compositor. The command was
`cargo run --release -p session-host --bin cobalt-session -- --headless --demo-apps`.

| Measurement | Value | Runs |
|---|---:|---|
| First draw of five surfaces | 220.3 ms | 217.1, 220.3, 220.5 |
| Full scripted preview | 351.1 ms | 340.1, 351.1, 378.2 |
| Total render time | 263.1 ms | 260.9, 263.1, 274.3 |
| One scripted input step (7 events) | 32 µs total | 29, 44, 32 |
| Surface memory | 9,000,096 bytes | one buffer per surface |
| Wallpaper cache | 8,294,400 bytes | 1920 x 1080 x 4 |
| Wallpaper builds / reuses | 1 / 3 | `PerfCounters` |
| Re-render of an unchanged frame | 0 surfaces, 0 presents | test and report |

The Stage 2 no-cache column (518 ms first draw, 1,070 ms preview, 1,023 ms render)
was measured on the same machine with a second build that passed
`background: None`. It was not rebuilt for this stage. The cache remains the
reason the five-surface draw is fast; it is built once per palette, screen size,
scale and blur setting.

### Live sway session (release, 1600 x 900, pixman software rendering)

Measured on Ubuntu 26.04.1 LTS in WSL2. There is no GPU, so these are not GPU
frame times.

| Measurement | Value | How |
|---|---:|---|
| Startup to first rendered desktop | 223, 264 and 428 ms | three scale-1 runs, log line `ready in`; 428 ms was the first run after a rebuild |
| Idle CPU over five seconds | 0.20% to 0.40% | two `/proc/<pid>/stat` deltas |
| Memory (RSS) | 67,184 to 67,340 KiB | `/proc/<pid>/status`, two samples |
| Wallpaper cache | 5,760,000 bytes | 1600 x 900 x 4 |
| Cache builds / reuses | 1 / 26 to 31 | live perf log |
| Pointer or key handling | 0.7 to 1.9 ms per event | `input_time_us` / events, three logged runs |
| Unchanged frame | 0 surfaces, 0 presents | dirty tracking |

The first wallpaper blur dominates startup. The 60 Hz timer wakes the loop even
when nothing is dirty; two five-second samples measured 0.20% and 0.40% of one
core. There is no GPU path yet (ADR-0003). Input time here is the session's
handling cost, not the compositor-to-photon latency.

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

This has not been run: the development machine has no `podman`, `docker` or
`buildah`, and installing one is a system-level change. The Fedora 45 package
names and the base tag were checked against the Fedora package index. See
`docs/known-issues.md` items 2 to 4.

## Commit style

Present tense, short subject line, then why the change exists. Keep the tree
buildable. Run `scripts/check.sh` before you commit.
