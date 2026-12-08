# Known issues

Every item is a real gap in this build. Nothing here is covered up.

## Blocking a usable desktop

1. **No window or session host.** The shell draws to a PNG. There is no Wayland
   connection, no input handling and no window management yet.
2. **No GTK application windows.** Settings, Software, Updates, Hardware and
   Gaming are not written. Appearance exists only as tokens and settings.
3. **The image has never been built.** `os/image/Containerfile` is written and
   the package list looks correct, but no build has run. It may need package
   name fixes.
4. **No compositor decision.** KWin versus Smithay is open (ADR-0007). Only
   layer-shell surfaces versus embedded drawing is decided in principle.

## Correctness gaps

5. **GPU model name is missing.** `system-core` reports the vendor and the PCI
   address, and marks the model as unavailable. It needs a PCI ID database
   (for example `pci.ids`) that is not bundled.
6. **No CPU usage in the widget.** Usage needs two `/proc/stat` samples. The
   function exists (`cpu_usage_between`); the shell does not call it on a timer.
7. **VRAM and fan readings** are read only when the driver exposes them. Many
   drivers do not.
8. **Time zone.** The preview prints UTC and formats the date itself. The
   session must send local time, or use the system time zone.

## Platform limits of the development machine

The libraries and the renderer were written and tested on Windows, because that
is the machine available. On Windows every hardware reading is reported as
unavailable by design, so the preview widget shows only the rows that exist
(CPU cores and platform name). On Fedora it shows memory, GPU, temperatures and
storage.

Nothing here is claimed to work on Fedora hardware yet, except the `/proc` and
`/sys` parsers, which are unit-tested against recorded file contents.

## Assets and content

9. Only 23 Lucide icons are embedded. The rest are added as screens need them.
10. Only Geist Regular and Medium are bundled. Inter, Noto Sans and JetBrains
    Mono are planned, not included.
11. No wallpapers are bundled. The preview draws a generated gradient.

## ArtCraft

12. Two application IDs are verified from the official site
    (`ai.storyteller.artcraft-launcher`, `ai.storyteller.pdfcraft`). The other
    IDs must be read from `flatpak remote-ls artcraft-oci`; they are not
    guessed. No ArtCraft application has been installed or tested by this
    project yet.

## Testing gaps

13. No test on real hardware, no frame-time measurement, no suspend test.
14. No installer, so no end-to-end install test.
15. Animations are implemented in `system-anim` but no surface uses them, so
    the animation code path is not exercised beyond unit tests.
