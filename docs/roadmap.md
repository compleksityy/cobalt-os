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

- `os/image/Containerfile` on `quay.io/fedora/fedora-bootc:45`.
- Flatpak remotes for Flathub and ArtCraft.
- Next: build it, boot it in a VM, test `bootc upgrade` and `bootc rollback`.
- Next: decide the storage layout (Btrfs) and test it on real hardware.

## Phase 3: Desktop prototype — partly done

Done: tokens, icon set, glass renderer, panel, dock, launcher, notifications,
layout engine, widget card, preview tool, tests.

Next:

- A session host: connect the shell to a Wayland session and accept input.
- Decide the compositor (see ADR-0007 open questions) and prove layer-shell
  surfaces.
- Animation: the motion engine exists, the shell does not animate yet.

## Phase 4: Personalisation

- Appearance application with live preview.
- Font import and fontconfig integration.
- Cursor and wallpaper management, per-monitor wallpapers.
- Layout presets that apply at once and persist.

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
