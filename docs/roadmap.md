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
- The image now installs the session host, Appearance, and the GTK 4 runtime
  libraries.
- Next: build it on a Fedora host, boot it in a VM, test `bootc upgrade` and
  `bootc rollback`.
- Next: add a compositor and a login manager, and a session file in
  `/usr/share/wayland-sessions`.
- Next: decide the storage layout (Btrfs) and test it on real hardware.

## Phase 3: Interactive desktop — core done, unverified on Fedora

Done and tested: surface plan, session host, pointer and key input, launcher
search and activation, application catalog, live settings reload, dirty-surface
rendering, launcher animation, headless preview with measurements.

Not done:

- **A Fedora development environment.** This is the blocking item. Nothing that
  talks to Wayland has been compiled.
- Real screenshots from a Wayland session.
- Compositor measurements (input latency, idle cost, frame time) for ADR-0008.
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
