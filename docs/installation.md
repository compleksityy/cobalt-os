# Installation

**There is no installable image yet.** No image has been built and no installer
exists. This page states the plan and the honest current state, so nobody
downloads a file that does not work.

## Current state

- No downloadable image. No ISO.
- The shell can be drawn as a preview with `cargo run -p shell` and the whole
  desktop can be drawn surface by surface with
  `cargo run -p session-host --bin cobalt-session -- --headless`
  (see `docs/development.md`).
- The image definition is `os/image/Containerfile`. It is written but never
  built: the development machine has no `podman`, `docker` or `buildah`. Every
  package name and the Fedora 45 base tag were checked against the Fedora package
  index. It includes KWin, SDDM, the Weston Wayland greeter and a Cobalt OS
  session file.

## Running the desktop today, without an image

There is one supported way to see the desktop on a real screen in this stage: build
and run the session host inside a normal Fedora Wayland session.

```sh
# On Fedora 45, inside a KWin (Plasma) or sway session
sudo dnf install -y gtk4-devel libadwaita-devel gtk4-layer-shell-devel \
    pkgconf-pkg-config gcc
cargo build --release -p session-host -p appearance
./target/release/cobalt-session
```

The session appears as a panel, a dock and a widget over the desktop of the
compositor you are already running. The Activities button opens the launcher.
`./target/release/appearance` opens the settings window, and changes reach the
panel and dock while it is open. The session reads the output size and whole
scale factor from the compositor, so `--width`, `--height` and `--scale` are only
needed for a test.

Requirements: a Wayland session whose compositor implements
`zwlr_layer_shell_v1`. KWin, sway, Hyprland, labwc, river, Wayfire and COSMIC do.
GNOME does not; the session stops with a message that says so.

High-DPI works at whole scale factors. On a 2x output the surfaces are logical
and the pixel buffers are twice the size; `grim` captures the physical pixels.
Fractional scaling and per-monitor layout are not implemented yet.

**The Fedora path has not been done yet.** The session host was built and run on
Ubuntu 26.04.1 LTS with sway 1.11 (headless, software rendering). Pointer and
keyboard input were verified through compositor virtual devices; there is no
physical input hardware in WSL2. The package commands above are Fedora's and were
not exercised. See `docs/known-issues.md` items 1 and 5 for exactly what that
means.

## Planned installation path

The operating system is an image, not a package list. Installation writes a
release image to a disk and boots it.

### From the image itself (development)

Run on a Fedora host with `podman`, with the target disk unmounted:

```sh
podman run --rm --privileged --pid=host -v /dev:/dev \
  -v /var/lib/containers/storage:/var/lib/containers/storage \
  cobalt-os:dev \
  bootc install to-disk --target-imgref cobalt-os:dev /dev/nvme0n1
```

`bootc install to-disk` sets up a simple layout, an EFI system partition and the
image's default filesystem. It is documented upstream as the simple path; the
graphical installer will use `bootc install to-filesystem` with a chosen layout.

Storage layout (Btrfs or XFS) is not decided yet. Fedora bootc has no default
filesystem, so this choice is ours and must be made before the first image.

### Planned graphical installer

1. Pick a language and a keyboard layout.
2. Pick a disk. Show what will be erased.
3. Choose a storage layout, with encryption offered.
4. Create the first user. No default password, no shared account.
5. Install the image, then reboot into the deployment.
6. First boot opens Welcome.

Encryption, dual boot and recovery are part of the installer design. They are not
implemented.

## First boot

- A user session starts the compositor and, inside it, the Cobalt OS session host.
- Welcome appears once and can be reopened from Software.
- Applications are installed with Software, from Flathub and the ArtCraft remote.
  The base image does not change.

The image installs KWin, SDDM and `/usr/share/wayland-sessions/cobalt.desktop`,
which starts KWin and runs `cobalt-session` inside it. None of that has been
booted: there is no build of the image yet, so "first boot" is still a plan, not
a behaviour.

## Updates and rollback

Planned: `bootc upgrade` downloads a new deployment. The previous deployment stays
bootable. `bootc rollback` switches back. The Updates application drives this
through a Polkit-authorised service. Not implemented yet.

## Migrating from 0.1

The settings file moved from `cmplx-os/settings.toml` to
`cobalt-os/settings.toml`. Nothing was released, so no migration is provided; a
file in the old location is ignored. Version 1 settings documents still load, and
the new `motion` section is filled with defaults.
