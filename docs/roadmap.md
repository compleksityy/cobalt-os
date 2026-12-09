# Roadmap

Targets, not deadlines. A milestone is done when it is tested, not when it is
written.

## Phase 1: Foundation — done

- Public repository, licences, contribution guide, code of conduct, security policy.
- Cargo workspace with lints, formatting and CI.
- Design tokens in Rust with contrast tests.
- Architecture notes and decision records.
- Repeatable build and test workflow.

## Phase 2: Fedora image — definition written, not built

- `os/image/Containerfile` on `quay.io/fedora/fedora-bootc:45`. The tag is real:
  Fedora 45 was released on 3 November 2026 and the bootc base image exists.
- Flatpak remotes for Flathub and ArtCraft.
- The image installs the session host, Appearance, the GTK 4 runtime libraries,
  KWin, SDDM and `/usr/share/wayland-sessions/cobalt.desktop`.
- Next: build it on a Fedora host, boot it in a VM, test `bootc upgrade` and
  `bootc rollback`. There is no `podman` and no Fedora host on the development
  machine, so the build could not be tried.
- Next: test the KWin session file. Only sway has run the desktop so far.
- Next: decide the storage layout (Btrfs) and test it on real hardware.

## Phase 3: Interactive desktop — works on sway, unverified on Fedora and KWin

Done and tested: surface plan, session host, pointer and key input, launcher
search and activation, application catalog, live settings reload, dirty-surface
rendering, launcher animation, control socket, wallpaper cache, headless preview
with measurements. The live desktop ran on sway 1.11 (headless) with real
screenshots and a real GTK 4 application window.

Not done:

- **A Fedora or KWin test.** The blocking item for the image and ADR-0008.
- Pointer input on a live surface (no pointer exists in the headless session).
- GPU frame time and input latency; the test session used software rendering.
- Dock auto-hide animation, workspaces, window rules.
- High-DPI buffers.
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
