#!/usr/bin/env bash
# Run the exact command from os/configs/wayland-sessions/cobalt.desktop:
#
#   kwin_wayland --xwayland --exit-with-session=/usr/bin/cobalt-session
#
# against a virtual output, then quit the session and check that both the
# session and KWin exit. This does not test SDDM, but it tests the session file's
# process contract on a real KWin.
set -u
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
BIN=${COBALT_BIN:-$ROOT/target/release/cobalt-session}

if [ -z "${COBALT_KWIN_INNER:-}" ]; then
    exec dbus-run-session -- env COBALT_KWIN_INNER=1 "$0" "$@"
fi

RUN=$(mktemp -d "${TMPDIR:-/tmp}/cobalt-kwin-session.XXXXXX")
mkdir -p "$RUN/runtime" "$RUN/home"
chmod 700 "$RUN/runtime"
export XDG_RUNTIME_DIR=$RUN/runtime
export HOME=$RUN/home
export XDG_CURRENT_DESKTOP=KDE
export XDG_SESSION_TYPE=wayland
export GSK_RENDERER=cairo
export WAYLAND_DISPLAY=wayland-0
unset SWAYSOCK

kwin_wayland --virtual --width 1600 --height 900 --xwayland \
    --socket wayland-0 --exit-with-session="$BIN" >"$RUN/kwin.log" 2>&1 &
KWIN_PID=$!

ready=0
for _ in $(seq 1 150); do
    if [ -S "$XDG_RUNTIME_DIR/cobalt-session.sock" ]; then
        ready=1
        break
    fi
    sleep 0.1
done
if [ "$ready" != 1 ]; then
    echo "FAIL session socket did not appear"
    tail -20 "$RUN/kwin.log"
    kill "$KWIN_PID" 2>/dev/null
    exit 1
fi

"$BIN" --quit >/dev/null 2>&1
for _ in $(seq 1 100); do
    if ! kill -0 "$KWIN_PID" 2>/dev/null; then
        wait "$KWIN_PID"
        status=$?
        grep -E "output .*at scale|buffer .*at scale|ready in" "$RUN/kwin.log" | head -12
        if [ "$status" -ne 0 ]; then
            echo "FAIL KWin exited with status $status"
            exit 1
        fi
        if ! grep -q 'ready in' "$RUN/kwin.log"; then
            echo "FAIL the Cobalt session never reached its ready state"
            exit 1
        fi
        echo "PASS KWin --exit-with-session stopped with the Cobalt session"
        exit 0
    fi
    sleep 0.1
done

echo "FAIL KWin stayed alive after the session quit"
kill "$KWIN_PID" 2>/dev/null
exit 1
