# Roadmap

Targets, not deadlines. A milestone is done when it is tested, not when it is
written.

## Phase 1: Foundation — done

- Public repository, licences, contribution guide, code of conduct, security policy.
- Cargo workspace with lints, formatting and CI.
- Design tokens in Rust with contrast tests.
- Architecture notes and decision records.
- Repeatable build and test workflow.

## Phase 2: Fedora image — built, not booted

- `os/image/Containerfile` on `quay.io/fedora/fedora-bootc:45`. The image was
  built on 10 December 2026 with Podman 5.7.0: 3.77 GB, image id
  `ded03290ba86`, `bootc container lint` with 14 checks passed and no warnings.
- Flatpak remotes for Flathub and ArtCraft are declared in
  `/etc/flatpak/remotes.d/`, not written into mutable `/var` state.
- The image installs the session host, Appearance, the GTK 4 runtime libraries,
  KWin 6.8.4, SDDM 0.21.0, the Weston Wayland greeter and
  `/usr/share/wayland-sessions/cobalt.desktop`.
- The Fedora image's own KWin 6.8.4 started `cobalt-session`, created the
  layer-shell surfaces and stopped cleanly in a privileged container.
- Next: boot it on a spare disk or VM, test SDDM login, `bootc upgrade` and
  `bootc rollback`. The image has no user account, so a test account must be
  added to a derived test image first (`docs/installation.md`).
- Next: decide the storage layout (Btrfs) and test it on real hardware.

## Phase 3: Interactive desktop — works on sway and KWin, not on a booted system

Done and tested: surface plan, session host, pointer and key input, launcher
search and activation, application catalog, live settings reload, dirty-surface
rendering, launcher animation, control socket, wallpaper cache, device-pixel
high-DPI buffers at 1.0, 1.25, 1.5, 1.75 and 2.0, headless preview with
measurements. The live desktop ran on sway 1.11 (headless) with real screenshots
and a real GTK 4 application window. It also ran on KWin 6.6.7 and on KWin 6.8.4
from the built image, with a virtual output and software rendering; the exact
session-file command was tested and KWin exited with the session.

Not done:

- **A booted Fedora image and SDDM login.** The remaining blocker; there is no
  user account or first-boot setup yet.
- A physical pointer and a physical keyboard; the sway test used compositor
  virtual devices. KWin has no virtual pointer protocol here.
- GPU frame time and compositor-to-photon input latency; the test sessions used
  software rendering. KWin screenshots are blocked by its EGL requirement.
- Dock auto-hide animation, workspaces, window rules.
- Per-monitor layout; only the first monitor is used. Fractional scale itself is
  implemented and tested.
- A D-Bus notification server.

## Phase 4: Personalisation — started

- Appearance application with 28 controls: theme, accent, glass, typography,
  icons, panel, dock, layout presets, motion, accessibility.
- Next: live preview inside the window, wallpaper management, font import and
  fontconfig integration, per-monitor wallpapers.

## Phase 5: System applications

- Settings (14 sections), Software (Flatpak), Updates (bootc), Hardware,
  Welcome. Files, Terminal, Text Editor and the small utilities from upstream
  where a rewrite adds no value.

## Phase 6: Gaming

- Steam and Proton setup, GameMode, MangoHud, Gamescope.
- Gaming application: profiles, launch options, controller testing.
- Measure frame times against a plain Fedora baseline before claiming anything.

## Phase 7: Creative

- Install the 17 Craft Apps through the official ArtCraft remote.
- Creative category in Software.
- Test install, start, file operations and updates for each app.

## Phase 8: Hardware and reliability

- NVIDIA (RTX 3060), AMD and Intel GPUs. Suspend, resume, multi-monitor, audio.
- Recovery and rollback tests.

## Phase 9: Beta — installer, compatibility matrix, security review.

## Phase 10: 1.0 — stable release, signed images, checksums, SBOM.
