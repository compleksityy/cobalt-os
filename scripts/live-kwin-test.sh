#!/usr/bin/env bash
# KWin validation: a private virtual 1600x900 KWin output, fractional scale
# changes through 1.25, 1.5, 1.75, 2.0 and 1.0, real screenshots through
# KWin's ScreenShot2 plugin, launcher open/close, and a clean quit.
#
# Needs: kwin-wayland, kscreen, python3-dbus, a release build.
# Usage: scripts/live-kwin-test.sh
set -u
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

# One private session bus for KWin, kscreen and the test clients.
if [ -z "${COBALT_KWIN_INNER:-}" ]; then
    exec dbus-run-session -- env COBALT_KWIN_INNER=1 "$0" "$@"
fi

BIN=${COBALT_BIN:-$ROOT/target/release/cobalt-session}
RUN=${KWIN_RUN:-$(mktemp -d "${TMPDIR:-/tmp}/cobalt-kwin.XXXXXX")}
OUT=$ROOT/out/kwin
mkdir -p "$OUT" "$RUN/runtime" "$RUN/home"
chmod 700 "$RUN/runtime"
export XDG_RUNTIME_DIR=$RUN/runtime
export HOME=$RUN/home
export XDG_CURRENT_DESKTOP=KDE
export XDG_SESSION_TYPE=wayland
export GSK_RENDERER=cairo
export WAYLAND_DISPLAY=wayland-0
unset SWAYSOCK

cleanup() {
    [ -n "${SESSION_PID:-}" ] && kill "$SESSION_PID" 2>/dev/null
    if [ -n "${KWIN_PID:-}" ]; then
        kill "$KWIN_PID" 2>/dev/null
        wait "$KWIN_PID" 2>/dev/null
    fi
    return 0
}
trap cleanup EXIT

# The screenshot plugin rejects unlisted callers. This test-only switch is
# KWin's documented opt-out; production KWin keeps the permission check.
KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 kwin_wayland --virtual --width 1600 --height 900 --scale 1 \
    --socket wayland-0 --no-lockscreen >"$RUN/kwin.log" 2>&1 &
KWIN_PID=$!
for _ in $(seq 1 100); do
    [ -S "$XDG_RUNTIME_DIR/wayland-0" ] && break
    sleep 0.1
done
sleep 1

OUTPUT=${KWIN_OUTPUT:-Virtual-0}
if ! kscreen-doctor -o 2>&1 | grep -q "Output:.*$OUTPUT"; then
    echo "FAIL kscreen-doctor did not list the KWin output $OUTPUT"
    kscreen-doctor -o 2>&1 | head -5
    exit 1
fi
echo "output=$OUTPUT"

scale_to() {
    kscreen-doctor "output.$OUTPUT.scale.$1" >/dev/null 2>&1
    sleep 3
    kscreen-doctor -o 2>&1 | grep -E "Geometry|Scale" | tr '\n' ' '
    echo
}

start_session() {
    "$BIN" --demo-apps >"$RUN/session-$1.log" 2>&1 &
    SESSION_PID=$!
    for _ in $(seq 1 100); do
        [ -S "$XDG_RUNTIME_DIR/cobalt-session.sock" ] && return 0
        sleep 0.1
    done
    echo "FAIL session socket did not appear"
    return 1
}

CAPTURED=1
capture() {
    python3 "$ROOT/scripts/kwin-screenshot.py" "$OUT/$1"
    status=$?
    if [ "$status" = 2 ]; then
        # KWin's ScreenShot2 effect needs its EGL backend. This environment
        # falls back to QPainter because /dev/dri is not accessible, so the
        # plugin returns its specific Cancelled error. Any other failure is a
        # test failure, not a reason to skip.
        echo "SKIP screenshot $1 (KWin is not using EGL)"
        CAPTURED=0
        return 0
    fi
    [ "$status" = 0 ] || exit 1
}

echo "=== scale 1.5 ==="
scale_to 1.5
start_session 15 || exit 1
sleep 1
capture 90-desktop-1.5.png
"$BIN" --toggle >/dev/null 2>&1
sleep 1
capture 91-launcher-1.5.png
"$BIN" --toggle >/dev/null 2>&1
sleep 1
"$BIN" --quit >/dev/null 2>&1
wait "$SESSION_PID"
echo "session 1.5 exit=$?"
SESSION_PID=

echo "=== scale 1.25 ==="
scale_to 1.25
start_session 125 || exit 1
sleep 1
capture 92-desktop-1.25.png
"$BIN" --quit >/dev/null 2>&1
wait "$SESSION_PID"
SESSION_PID=

echo "=== scale 1.75 ==="
scale_to 1.75
start_session 175 || exit 1
sleep 1
capture 93-desktop-1.75.png
"$BIN" --quit >/dev/null 2>&1
wait "$SESSION_PID"
SESSION_PID=

echo "=== scale 1.0 ==="
scale_to 1.0
start_session 10 || exit 1
sleep 1
capture 94-desktop-1.0.png
"$BIN" --quit >/dev/null 2>&1
wait "$SESSION_PID"
SESSION_PID=

echo "=== scale 2.0 ==="
scale_to 2.0
start_session 20 || exit 1
sleep 1
capture 95-desktop-2.0.png
"$BIN" --quit >/dev/null 2>&1
wait "$SESSION_PID"
SESSION_PID=

echo "=== session logs ==="
grep -hE "output .*at scale|buffer .*at scale|ready in" "$RUN"/session-*.log | head -30
echo "=== image sizes ==="
if [ "$CAPTURED" = 1 ]; then
    python3 - "$OUT" <<'PY'
import struct, sys, os
names = (
    "90-desktop-1.5.png", "91-launcher-1.5.png", "92-desktop-1.25.png",
    "93-desktop-1.75.png", "94-desktop-1.0.png", "95-desktop-2.0.png",
)
for name in names:
    path = os.path.join(sys.argv[1], name)
    try:
        with open(path, "rb") as f:
            head = f.read(24)
    except OSError as error:
        sys.exit(f"missing capture {name}: {error}")
    w, h = struct.unpack(">II", head[16:24])
    if (w, h) != (1600, 900):
        sys.exit(f"{name}: expected 1600x900, got {w}x{h}")
    print(f"{name}: {w}x{h}")
PY
else
    echo "SKIP image checks: no screenshots on the QPainter backend"
fi

# A 1600x900 output is 1280x720 logical at 1.25, 1067x600 at 1.5,
# 914x514 at 1.75 and 800x450 at 2.0. The capture is 1600x900 in every case.
if [ "$CAPTURED" = 0 ]; then
    echo "NOTE screenshots unavailable; geometry below comes from session logs"
fi
if grep -q 'output 1280x720 at scale 1.25' "$RUN/session-125.log" \
    && grep -q 'wallpaper buffer 1600x900 at scale 1.25' "$RUN/session-125.log" \
    && grep -q 'output 1067x600 at scale 1.5' "$RUN/session-15.log" \
    && grep -q 'wallpaper buffer 1601x900 at scale 1.5' "$RUN/session-15.log" \
    && grep -q 'output 914x514 at scale 1.75' "$RUN/session-175.log" \
    && grep -q 'wallpaper buffer 1600x900 at scale 1.75' "$RUN/session-175.log" \
    && grep -q 'output 1600x900 at scale 1' "$RUN/session-10.log" \
    && grep -q 'output 800x450 at scale 2' "$RUN/session-20.log"; then
    if [ "$CAPTURED" = 1 ]; then
        echo "PASS KWin layer surfaces, captures and all five scales"
    else
        echo "PASS KWin layer surfaces and all five scales; captures blocked by the QPainter backend"
    fi
else
    echo "FAIL KWin session log did not contain the expected scales"
    exit 1
fi
