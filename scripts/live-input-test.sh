#!/usr/bin/env bash
# Live pointer and keyboard validation through a wlroots virtual pointer.
# No physical mouse exists in WSL2; the compositor treats the virtual device as a
# pointer and delivers wl_pointer events to GTK.
#
# Needs: sway, grim, wtype, a release build. Run from anywhere:
#   scripts/live-input-test.sh
set +e
source "$(dirname "$0")/live-common.sh"

live_prepare live-input
trap live_cleanup EXIT

live_build || exit 1
live_sway_config
live_start_sway || exit 1
sleep 1

export COBALT_LOG_INPUT=1
export COBALT_LOG_PERF=1
live_start_session || exit 1
sleep 2
grim "$OUT/50-before.png"
echo "=== seats ==="
swaymsg -t get_seats

live_start_probe || exit 1
sleep 0.5

echo "=== panel launcher button ==="
live_send "move 50 17" 0.5
live_send "motion 1 1" 0.5
grim "$OUT/51-panel-hover.png"
live_send "click left" 0.7
grim "$OUT/52-launcher-open.png"
live_send "motion 80 120" 0.4
grim "$OUT/53-launcher-hover.png"

echo "=== launcher keyboard: type, arrows, Tab, Enter ==="
wtype -s 300 'app'
sleep 0.5
grim "$OUT/54-typed.png"
wtype -s 300 -k Down
sleep 0.5
grim "$OUT/55-arrow.png"
wtype -s 300 -k Tab
sleep 0.5
grim "$OUT/56-tab.png"
wtype -s 300 -k Escape
sleep 0.8
grim "$OUT/57-escape.png"

echo "=== panel hover again after close ==="
live_send "move 800 300" 0.3
live_send "move 50 17" 0.4
live_send "motion 1 1" 0.5
grim "$OUT/58-panel-hover-2.png"

echo "=== dock hover and click ==="
live_send "move 691 849" 0.4
live_send "motion 1 1" 0.6
grim "$OUT/59-dock-hover.png"
live_send "click left" 0.8
grim "$OUT/60-dock-click.png"

echo "=== right click closes the launcher ==="
live_send "move 50 17" 0.4
live_send "click left" 0.7
grim "$OUT/61-launcher-reopen.png"
live_send "move 800 500" 0.3
live_send "click right" 0.7
grim "$OUT/62-right-click-close.png"

echo "=== quit ==="
live_send "quit" 0.2
"$BIN" --quit
sleep 1
grim "$OUT/63-after-quit.png"

echo "=== session log ==="
cat "$OUT/session.log"
echo "=== probe log ==="
cat "$OUT/probe.log"
ls -l "$OUT"

# The right-click close is the check that failed before Stage 2.5.
if grep -q 'Press { button: Right' "$OUT/session.log"; then
    echo "PASS right click reached the session"
else
    echo "FAIL right click did not reach the session"
    exit 1
fi
