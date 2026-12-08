# ArtCraft integration

ArtCraft is the creative software ecosystem for Cobalt OS. It is third-party
software and is not modified, rebuilt or repackaged here.

## Verified facts

Checked against the official site on 8 December 2026.

- Home: <https://getartcraft.com/>
- Catalogue: <https://getartcraft.com/apps> — 17 Craft Apps, native Rust builds
  for macOS, Windows and Linux.
- Linux repositories: <https://getartcraft.com/linux>
- Launcher source: <https://github.com/storytold/craft-launcher>
- Launcher releases: <https://github.com/storytold/craft-launcher/releases>

## Install commands (from the official Linux page)

```sh
# Add the ArtCraft OCI Flatpak remote (exact official command)
flatpak remote-add --user --if-not-exists artcraft-oci https://getartcraft.com/artcraft-oci.flatpakrepo

# List what the remote offers
flatpak remote-ls artcraft-oci

# Install the launcher and one application; IDs as published
flatpak install --user artcraft-oci ai.storyteller.artcraft-launcher ai.storyteller.pdfcraft
```

A single application can also be installed from its descriptor, for example
`https://getartcraft.com/apps/pdfcraft/pdfcraft-oci.flatpakref`.

Fedora users can use the official RPM repository instead. The commands are on
the Linux page. We do not copy them here, because they change with each release.

## Application IDs

Only these two IDs are verified from the official site:

| Application | Flatpak ID |
|---|---|
| ArtCraft Launcher | `ai.storyteller.artcraft-launcher` |
| PdfCraft | `ai.storyteller.pdfcraft` |

The remaining IDs follow the same `ai.storyteller.<name>` pattern, but the
pattern is not a fact until it is read from the remote. Run
`flatpak remote-ls artcraft-oci --columns=application,name` and add the exact
values here. Do not guess an ID for a package manifest.

## The 17 Craft Apps

PhotoCraft (image editing), VectorCraft (vector illustration), FilmCraft (video),
LightCraft (photo library and raw developer), PdfCraft (PDF workbench),
EffectCraft (motion graphics and VFX), AniCraft (2D vector animation),
DesignCraft (page layout), FigCraft (interface design), TextureCraft (3D texture
painting), MaterialCraft (procedural materials), SoundCraft (audio workstation),
WordCraft (word processing), DeckCraft (presentations), CADCraft (CAD),
GridCraft (spreadsheets), Craft Anything (software exploration).

Every one of them lists Linux installers. Several are marked "in development" or
"early alpha" by ArtCraft — that is their status, not ours, and it must be shown
to the user rather than hidden.

## Integration rules for this project

1. Install through the official remote or the official launcher. Never
   re-package.
2. Do not rename an application. The names above are the official ones.
3. Show a Creative category in Software that lists these applications.
4. Keep ArtCraft's own update path working. If the launcher is installed, it
   updates its apps. Do not fight it.
5. If an application is unavailable on Linux, say so. Do not substitute another
   program.
6. Check each licence before any redistribution. Redistribution is not planned.

## Status in this project

The image adds the official remote (`os/image/Containerfile`). The launcher is
not installed yet: the install must be tested on a built image first, and that
has not happened. No Craft App has been installed, started or tested by this
project.
