# Development

## Requirements

- Rust stable (see `rust-toolchain.toml`). `rustup` installs the right version.
- A C toolchain, for the crates that build C code.
- `cargo`, `rustfmt` and `clippy`.
- For the live desktop only: GTK 4, libadwaita and libgtk4-layer-shell development
  files, on Linux.
- For the image only: `podman` on Linux. The build stage is Fedora 45, so the
  host does not have to be Fedora.

## Verified Linux environment

The live desktop was built and run on **Ubuntu 26.04.1 LTS inside WSL2** (16
cores, 15 GiB) on sway and on KWin. What was installed with `apt`:

```sh
sudo apt install -y \
    build-essential pkg-config \
    libgtk-4-dev libadwaita-1-dev libgtk4-layer-shell-dev \
    libwayland-dev wayland-protocols \
    sway grim wtype wlrctl foot jq dbus-x11 \
    kwin-wayland kscreen kwin-common python3-dbus
```

Versions measured: GTK 4.22.4, libadwaita 1.9.1, libgtk4-layer-shell 1.3.0,
sway 1.11, KWin 6.6.7 with kscreen. The Rust toolchain was `1.100.1` from
`rustup`. KWin runs with its virtual backend and software QPainter rendering
because WSL2 exposes no accessible DRM device to the user.

The Fedora 45 image was built with **Podman 5.7.0 rootless** in the same WSL2
guest. Its build stage compiled the whole GTK workspace with Fedora 45's Rust
1.100.0; the final image's KWin 6.8.4 started the Cobalt session.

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

### A virtual KWin session

KWin is the compositor the image ships. This runs a private 1600 x 900 virtual
output without touching the WSLg session:

```sh
scripts/live-kwin-test.sh
```

The script starts its own D-Bus session, KWin, kscreen and `cobalt-session`, then
changes the output through 1.5, 1.25, 1.75, 1.0 and 2.0. It checks the logical
geometry and buffer sizes against the session log and, on a machine where KWin
has EGL, captures screenshots with `scripts/kwin-screenshot.py`. This machine
cannot capture: KWin's ScreenShot2 plugin requires EGL and the QPainter fallback
returns `Error.Cancelled`. The script reports that as SKIP, not PASS.

To check the command from the session desktop entry and its shutdown contract:

```sh
scripts/kwin-session-file-test.sh
```

It runs `kwin_wayland --xwayland --exit-with-session=cobalt-session`, waits for
the control socket, sends `--quit`, and fails if KWin stays alive. The same
script ran inside the built Fedora image with KWin 6.8.4 (privileged container,
because the Fedora binary carries `cap_sys_nice`).

KWin does not offer `zwlr_virtual_pointer_manager_v1`, so the sway pointer probe
cannot drive it. KWin's own D-Bus `/VirtualKeyboard` object only shows an
on-screen keyboard; it cannot inject keys. Physical input is therefore still
untested on KWin (known issue 7).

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
`scripts/live-kwin-test.sh` and `scripts/kwin-session-file-test.sh` do the KWin
checks. `scripts/check-image-config.sh` validates the desktop entries, SDDM
configuration and Containerfile paths without a container.

Set `COBALT_LOG_INPUT=1` to log every pointer and key event and the actions it
produced. Set `COBALT_LOG_PERF=1` to log the perf counters every 300 frames.

## Fedora development environment

The commands below are the target recipe. The image build itself ran in a Fedora
45 container and compiled every crate, but the interactive desktop was not run
on a Fedora host.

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

> **Status:** Fedora 45's `cargo`, GTK 4 and libadwaita packages compiled the
> workspace in the image build stage. The interactive GTK session was run on
> Ubuntu 26.04 and inside the built Fedora image, not on a Fedora host. See
> `docs/known-issues.md` item 1 for what that does and does not prove.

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

## High-DPI and fractional scaling

The renderer draws in logical pixels but owns a pixmap at the device scale:
`Canvas::with_scale(1280, 720, 1.25)` allocates 1600 x 900 pixels, rasterises
text at 1.25x and maps one border pixel to one device pixel. `SurfaceImage` keeps
the device dimensions. The GTK draw function maps the buffer to the widget's
allocated logical rectangle (`logical / buffer`); GTK and the compositor then
apply the output scale. This absorbs the one-pixel rounding that fractional
protocols allow.

The live session reads GDK's monitor `scale` property, which is fractional on
KWin, and falls back to `scale_factor()` on older GTK. Without `--width`,
`--height` or `--scale` it follows the first monitor, checked once a second. An
explicit flag wins. A scale change rebuilds the wallpaper cache and redraws at
the new device size without restarting.

Measured on KWin 6.6.7 with a 1600 x 900 virtual output:

| Requested | Logical output | Wallpaper buffer | Panel buffer |
|---:|---:|---:|---:|
| 1.0 | 1600x900 | 1600x900 | 1600x34 |
| 1.25 | 1280x720 | 1600x900 | 1600x43 |
| 1.5 | 1067x600 | 1601x900 | 1601x51 |
| 1.75 | 914x514 | 1600x900 | 1600x60 |
| 2.0 | 800x450 | 1600x900 | 1600x68 |

KWin reports 175% as an effective 1.7509727 on a 914x514 logical output; rounding
one 1600-wide buffer over 914 logical pixels cannot produce exact 1.75. The
desktop maps the whole buffer to the allocated rectangle, so the pixel grid is
still correct.

Per-monitor layout is not implemented: only the first monitor is used. Live
pointer accuracy at fractional scales was not tested because KWin has no virtual
pointer protocol in this environment and WSL2 has no hardware. Hit-testing uses
logical coordinates and has tests at each scale; see known issue 7.

KWin cannot provide screenshots here because its screenshot plugin needs EGL and
this machine falls back to QPainter. The table comes from the session's own
`output ... at scale` and `buffer ... at scale` log lines, not from images.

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
./scripts/check-image-config.sh
```

Verified on 10 December 2026 with Podman 5.7.0 on Ubuntu 26.04.1 LTS in WSL2.
The build stage pulled Fedora 45, installed the GTK development packages,
compiled `session-host`, `appearance`, `shell` and `welcome`, and installed the
binaries into the final image. The final image contains KWin 6.8.4, SDDM
0.21.0, GTK 4.24.2, libadwaita 1.10.0 and gtk4-layer-shell 1.3.0, and passes
`bootc container lint`.

The image has not been booted. There is no user account (by design), no
first-boot setup and no installer. See `docs/installation.md` for the safe
testing procedure and `docs/known-issues.md` items 1 to 5.

## Commit style

Present tense, short subject line, then why the change exists. Keep the tree
buildable. Run `scripts/check.sh` before you commit.
