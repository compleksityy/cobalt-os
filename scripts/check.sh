#!/bin/sh
# Run every check the project requires. Stop at the first failure.
set -eu

cd "$(dirname "$0")/.."

echo "== formatting =="
cargo fmt --all -- --check

echo "== clippy =="
cargo clippy --workspace --all-targets -- -D warnings

echo "== tests =="
cargo test --workspace

echo "== shell preview =="
cargo run -q -p shell -- --out out/desktop.png --launcher-out out/launcher.png --json out/layout.json
cargo run -q -p welcome -- --out out/welcome.png

echo "== session surfaces (headless) =="
cargo run -q -p session-host --bin cobalt-session -- --headless --out out/session

echo "== appearance model =="
cargo run -q -p appearance -- --print > /dev/null

echo "all checks passed"
