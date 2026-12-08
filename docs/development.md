# Development

## Requirements

- Rust stable (see `rust-toolchain.toml`). `rustup` installs the right version.
- A C toolchain, for the crates that build C code.
- `cargo`, `rustfmt` and `clippy`.
- For the image only: `podman` on a Fedora host.

No GTK packages are needed to build or test the libraries in this repository.
The GTK window host is not written yet; see `docs/known-issues.md`.

## Build and test

```sh
cargo build --workspace
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

`scripts/check.sh` runs all four in order and stops at the first failure.

## Run the preview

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

## Settings file

`$XDG_CONFIG_HOME/cmplx-os/settings.toml`, or `~/.config/cmplx-os/settings.toml`.
Values outside their range are clamped on read, so a hand edit cannot break the
desktop. A file that is not valid TOML is ignored and defaults are used.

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

## Building the image

```sh
podman build -f os/image/Containerfile -t cmplx-os:dev .
podman run --rm cmplx-os:dev bootc container lint
```

This has not been run yet. See `docs/known-issues.md`.

## Commit style

Present tense, short subject line, then why the change exists. Keep the tree
buildable. Run `scripts/check.sh` before you commit.
