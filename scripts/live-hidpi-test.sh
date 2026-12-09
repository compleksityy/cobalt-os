#!/usr/bin/env bash
# High-DPI validation: run the desktop on a 2x output, capture it, then change
# the output scale while the session is live.
#
# Needs: sway, grim, python3, a release build.
set +e
source "$(dirname "$0")/live-common.sh"

live_prepare live-hidpi
trap live_cleanup EXIT

live_build || exit 1
cat >"$OUT/sway.conf" <<'EOF'
output HEADLESS-1 resolution 1600x900 bg #0b0f14 solid_color
output HEADLESS-1 scale 2
xwayland disable
EOF
live_start_sway || exit 1
sleep 1

export COBALT_LOG_PERF=1
live_start_session || exit 1
sleep 2
grim "$OUT/80-hidpi-desktop.png"
"$BIN" --toggle
sleep 0.8
grim "$OUT/81-hidpi-launcher.png"

echo "=== change the output scale to 1 while the session is live ==="
swaymsg output HEADLESS-1 scale 1
sleep 2.5
grim "$OUT/82-after-scale-change.png"
"$BIN" --quit
sleep 0.8

echo "=== session log ==="
cat "$OUT/session.log"
echo "=== screenshot sizes ==="
python3 - "$OUT" <<'PY'
import struct, sys, glob, os
for path in sorted(glob.glob(os.path.join(sys.argv[1], "*.png"))):
    with open(path, "rb") as f:
        head = f.read(24)
    w, h = struct.unpack(">II", head[16:24])
    print(f"{os.path.basename(path)}: {w}x{h}")
PY

# 1600x900 at scale 2 is 800x450 logical pixels and a 1600x900 capture.
if grep -q 'output 800x450 at scale 2' "$OUT/session.log" \
    && grep -q 'output 1600x900 at scale 1' "$OUT/session.log"; then
    echo "PASS 2x startup and live scale change"
else
    echo "FAIL expected output sizes were not logged"
    exit 1
fi
