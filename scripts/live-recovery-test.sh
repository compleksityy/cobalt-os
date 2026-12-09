#!/usr/bin/env bash
# Recovery checks: a session killed with SIGKILL leaves a stale socket; the next
# session must replace it. Then the compositor is killed under a live session.
#
# Needs: sway, grim, a release build.
set +e
source "$(dirname "$0")/live-common.sh"

live_prepare live-recovery
trap live_cleanup EXIT

live_build || exit 1
live_sway_config
live_start_sway || exit 1
sleep 1

SOCK=$XDG_RUNTIME_DIR/cobalt-session.sock

echo "=== first session, then SIGKILL ==="
"$BIN" --demo-apps >"$OUT/first.log" 2>&1 &
FIRST=$!
live_wait_for_session || exit 1
sleep 1
"$BIN" --toggle >/dev/null 2>&1
kill -9 "$FIRST"
wait "$FIRST" 2>/dev/null
sleep 0.5
if [ -S "$SOCK" ]; then
    echo "stale socket left behind: yes"
else
    echo "stale socket left behind: no"
fi

echo "=== second session must replace the stale socket ==="
"$BIN" --demo-apps >"$OUT/second.log" 2>&1 &
SESSION_PID=$!
live_wait_for_session || exit 1
sleep 1
echo "control answer: $("$BIN" --toggle 2>&1)"
sleep 0.6
grim "$OUT/90-after-stale-socket.png"
cat "$OUT/second.log"

echo "=== compositor dies under the session ==="
kill "$SWAY_PID"
for i in $(seq 1 40); do
    kill -0 "$SESSION_PID" 2>/dev/null || break
    sleep 0.1
done
if kill -0 "$SESSION_PID" 2>/dev/null; then
    echo "session survived compositor loss"
    kill -9 "$SESSION_PID" 2>/dev/null
else
    echo "session exited after compositor loss"
fi
wait "$SESSION_PID" 2>/dev/null
STATUS=$?
echo "second exit status: $STATUS"
echo "socket after compositor loss: $( [ -e "$SOCK" ] && echo present || echo removed )"
ls -l "$OUT"

if [ "$STATUS" -eq 1 ] && [ -e "$SOCK" ]; then
    echo "PASS exit status 1 and the documented stale socket"
else
    echo "FAIL expected exit status 1 with a socket left on disk"
    exit 1
fi
