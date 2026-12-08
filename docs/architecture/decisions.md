# Decisions

Short records of choices that are expensive to change later. Each one states
the options, the choice and the reason.

## ADR-0001: Fedora bootc as the base, not a custom distribution

**Options.** (a) Build a distribution from packages. (b) Derivative image on
Fedora bootc. (c) Remix of an existing desktop ISO.

**Decision.** (b) Fedora bootc.

**Why.** bootc gives atomic, versioned deployments, rollback and a single
container image as the build artefact. A package-built distribution would make
this a distribution project, not a desktop project. A live-ISO remix has no
rollback story.

**Cost.** Desktop configuration must live in the image. Normal applications
must come from Flatpak. Both are acceptable and match the product rules.

**Proof needed.** A built image that boots in a VM and rolls back. Not done yet.

## ADR-0002: GTK4 plus libadwaita for application windows

**Options.** (a) GTK4 + libadwaita via `gtk4-rs`. (b) iced. (c) Slint.
(d) egui.

**Decision.** (a), with the design system on top.

**Why.** GTK4 is the mature Wayland client toolkit on Fedora: text input,
input methods, accessibility (AT-SPI), file choosers, portals and HiDPI all
work today. The project needs a screen reader and keyboard navigation from the
start; rebuilding that in a younger toolkit is a large cost.

iced and Slint are excellent for new UI but would mean writing the accessible
tree, text shaping integration and portal plumbing ourselves. egui is not
suited to long-lived desktop windows.

**Cost.** GTK is C, and the Rust bindings are safe wrappers. Drawing the custom
shell inside GTK widgets is possible but limited; that is why the shell has its
own renderer.

**Note.** This machine cannot build GTK (no `gtk4` development files on
Windows). So the shared libraries and the renderer are written to be portable
and are tested here. GTK windows are added on Fedora.

## ADR-0003: A software renderer for shell surfaces

**Options.** (a) Draw shell surfaces with GTK widgets and CSS. (b) Draw with a
GPU toolkit (Vulkan/OpenGL). (c) Draw to a pixmap on the CPU (this crate).

**Decision.** (c) for the prototype and for the glass effects; revisit with the
compositor.

**Why.** Glass needs a real blur of the content behind a surface. CSS
`backdrop-filter` in GTK does not exist for arbitrary regions. A CPU renderer
gives exact control of blur, tint, border and highlight, it is testable to the
pixel, and it produces deterministic PNGs for review. It also works on a build
machine with no GPU.

**Cost.** CPU time. Measured later; the plan is to cache the blurred backdrop
and invalidate it only when the background changes.

## ADR-0004: Lucide for system icons, application assets for applications

**Decision.** Lucide (ISC) for interface icons. Application icons come from the
application's own desktop entry when available.

**Why.** One stroke width and one grid give a consistent look, and the licence
allows redistribution. Third-party applications keep their own icons; we do not
invent branded glyphs for them.

## ADR-0005: Settings as one TOML file with clamping and a schema version

**Options.** (a) GSettings/dconf. (b) One TOML file per user. (c) JSON.

**Decision.** (b).

**Why.** It is readable, diffable, easy to back up, and testable without a
session bus. GSettings would tie the settings to GTK's schema compiler and make
portable tests harder; it can still be used later for desktop-integration keys
that other components expect.

**Cost.** We own migration. `schema_version` and `migrate()` exist for that
reason, and `clamped()` protects the renderer from bad values.

## ADR-0006: ArtCraft is integrated, not rewritten or replaced

**Decision.** Use the official ArtCraft Flatpak OCI remote and the official
ArtCraft Launcher. Document names and IDs exactly as published.

**Why.** ArtCraft already ships native, open-source Linux builds of all 17
Craft Apps, and an official launcher that keeps them current. Re-packaging them
would break their update path and duplicate work.

**Facts checked.** The remote is
`https://getartcraft.com/artcraft-oci.flatpakrepo`, remote name `artcraft-oci`.
Verified application IDs: `ai.storyteller.artcraft-launcher`,
`ai.storyteller.pdfcraft`. Other IDs must be read from
`flatpak remote-ls artcraft-oci` before they are written down. See
`packaging/artcraft.md`.

## ADR-0007: No telemetry, no accounts, no hidden services

**Decision.** The system ships no analytics and no remote administration. A
diagnostics toggle exists and is off by default; it exports a local file the
user can inspect and send themselves.

**Why.** This is a product rule. It also removes a whole class of secret
management from the project: there is no project API key to protect.

## ADR-0008: Layer-shell surfaces and a layer-shell host

The full record, including the compositor comparison, is
[ADR-0008](../decisions/ADR-0008-compositor-evaluation.md).

**Decision.** The shell draws layer-shell surfaces through GTK 4 and
`libgtk4-layer-shell`. The surface plan lives in the portable `system-wayland`
crate. KWin (Plasma) is the first compositor to test against; no custom
compositor is written in this stage. A compositor without
`zwlr_layer_shell_v1` is refused with a reason.

**Why.** A panel is not a window: it needs an anchor, a stacking layer, an
exclusive zone and no taskbar entry. Layer shell is the protocol built for that
and every major compositor except Mutter implements it.

**Status.** The decision is implemented and unit-tested. It has not been verified
on a running compositor; no measured latency or frame-time numbers exist yet, and
ADR-0008 says so explicitly.

## Open questions

- Final Cobalt OS session: a configured KWin session, or a compositor built on
  Smithay? Needs measured input latency and a working HDR/VRR story. Not decided.
- Identifier rename: application ids still use the old `org.cmplx.*` prefix. A
  rename needs a reverse-DNS name and a settings migration for the pinned dock
  list.
