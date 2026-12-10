# Installation

**There is no published image and no installer.** The Fedora 45 bootc image
builds locally, but it has not been booted, has no user account by design, and is
not ready for daily use. This page states the exact current state and the safe
way to test it, so nobody installs it over a working system.

## Current state

- The local image is built with:
  `podman build -f os/image/Containerfile -t cobalt-os:dev .`
- It contains KWin 6.8.4, SDDM 0.21.0, the Weston Wayland greeter, GTK 4.24.2,
  libadwaita 1.10.0, gtk4-layer-shell 1.3.0, `cobalt-session` and Appearance.
- The exact command in the Cobalt session file has run on KWin 6.8.4 from this
  image, with a virtual output and software rendering. The panel, dock, widget,
  wallpaper and launcher were created, and the session stopped KWin cleanly.
- `bootc container lint` passes all checks. There is no ISO, registry push,
  signature or installer UI.
- The image has never been booted with SDDM, and it has no account or first-boot
  setup. SDDM would show no user to log in as.

## Running the desktop without an image

The supported way to see the desktop on a normal machine is still to build the
session host inside an existing Fedora Wayland session:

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
panel and dock while it is open. The session reads the output size and fractional
scale from the compositor, so `--width`, `--height` and `--scale` are only needed
for a test.

Requirements: a Wayland session whose compositor implements
`zwlr_layer_shell_v1`. KWin, sway, Hyprland, labwc, river, Wayfire and COSMIC do.
GNOME does not; the session stops with a message that says so.

High-DPI works at 1.0, 1.25, 1.5, 1.75 and 2.0 on KWin in this repository's
tests. Per-monitor layout is not implemented; only the first monitor is used.
KWin's screenshot plugin needs EGL, so this machine cannot capture its output, but
the session's own log records the logical output and device-buffer sizes.

**The Fedora host path has not been done yet.** The GTK session was built and run
on Ubuntu 26.04.1 LTS and inside the built Fedora image in a container. Pointer
and keyboard input were verified through compositor virtual devices on sway;
KWin has no virtual pointer protocol here and WSL2 has no physical input. See
`docs/known-issues.md` items 1 and 7.

## Safe testing procedure

**Do not run `bootc install` against the disk that holds your working system.**
It erases the target. Use a spare physical disk in a test machine, or a virtual
machine whose disk you can discard.

There are two blockers before a useful login:

1. The image has no account. For a local test only, derive a test image with one:
   ```sh
   podman run --name cobalt-test cobalt-os:dev useradd -m -G wheel cobalt
   podman exec -it cobalt-test passwd cobalt     # choose a test password
   podman commit cobalt-test cobalt-os:test
   ```
   This test image is not a release artifact. The real first-boot setup flow does
   not exist yet.
2. The image has not been booted. Expect failures that only a boot can find.

From a Fedora host with the image in root's container storage, with the target
disk unmounted:

```sh
podman run --rm --privileged --pid=host -v /dev:/dev \
  -v /var/lib/containers/storage:/var/lib/containers/storage \
  cobalt-os:test \
  bootc install to-disk --target-imgref cobalt-os:test /dev/nvme0n1
```

Replace `/dev/nvme0n1` with the **spare** disk, never the host disk. The command
writes an EFI system partition and the image's default filesystem. The storage
layout for real installations is still undecided; Fedora bootc has no default
filesystem, so Btrfs or XFS must be chosen before a release.

The graphical installer does not exist. Its planned flow is:

1. Pick a language and a keyboard layout.
2. Pick a disk. Show what will be erased.
3. Choose a storage layout, with encryption offered.
4. Create the first user. No default password, no shared account.
5. Install the image, then reboot into the deployment.
6. First boot opens Welcome.

Encryption, dual boot and recovery are part of the installer design. They are not
implemented.

## First boot

The image enables SDDM and defaults to `graphical.target`. SDDM reads the session
list from `/usr/share/wayland-sessions`; `cobalt.desktop` starts:

```text
kwin_wayland --xwayland --exit-with-session=/usr/bin/cobalt-session
```

After login, the panel, dock, launcher and widget should appear. Appearance is in
the application catalog. Settings are written to
`$XDG_CONFIG_HOME/cobalt-os/settings.toml` and are read again at the next login.
Logging out should return to SDDM.

None of the paragraph above has been observed on a booted image. It is the
contract the image is built to, and the next test is a boot on a spare disk or a
VM. The session command itself has been run on KWin from this image.

## Updates and rollback

Planned: `bootc upgrade` downloads a new deployment. The previous deployment stays
bootable. `bootc rollback` switches back. The Updates application drives this
through a Polkit-authorised service. Not implemented yet.

## Migrating from 0.1

The settings file moved from `cmplx-os/settings.toml` to
`cobalt-os/settings.toml`. Nothing was released, so no migration is provided; a
file in the old location is ignored. Version 1 settings documents still load, and
the new `motion` section is filled with defaults.
