#!/usr/bin/env bash
# Live reliability checks: Enter activation, navigation, live settings, a second
# session, idle CPU and memory, and a clean shutdown.
#
# Needs: sway, grim, wtype, a release build.
set +e
source "$(dirname "$0")/live-common.sh"

live_prepare live-reliability
trap live_cleanup EXIT

live_build || exit 1
live_sway_config
live_start_sway || exit 1
sleep 1

cat >"$OUT/settings.toml" <<'EOF'
schema_version = 2
[appearance]
mode = "dark"
accent = "#3585FF"
EOF

export COBALT_LOG_INPUT=1
export COBALT_LOG_PERF=1
live_start_session --settings "$OUT/settings.toml" || exit 1
sleep 1.5
grim "$OUT/70-start.png"

live_start_probe || exit 1

echo "=== open with the panel button ==="
live_send "move 50 17" 0.3
live_send "motion 1 1" 0.4
live_send "click left" 0.7
grim "$OUT/71-open.png"

echo "=== Home, End and Enter launch the first result ==="
wtype -s 300 -k End
sleep 0.4
grim "$OUT/72-end.png"
wtype -s 300 -k Home
sleep 0.4
grim "$OUT/73-home.png"
wtype -s 300 -k Return
sleep 0.8
grim "$OUT/74-enter-launched.png"

echo "=== type a query and launch with Enter ==="
live_send "move 50 17" 0.3
live_send "click left" 0.7
wtype -s 300 'term'
sleep 0.5
grim "$OUT/75-query.png"
wtype -s 300 -k Return
sleep 0.8
grim "$OUT/76-query-launched.png"

echo "=== live settings change: light theme, orange accent ==="
cat >"$OUT/settings.toml" <<'EOF'
schema_version = 2
[appearance]
mode = "light"
accent = "#FF8A00"
EOF
sleep 1.2
grim "$OUT/77-light.png"

echo "=== a second session must not disturb the first ==="
timeout 6 "$BIN" >"$OUT/second.log" 2>&1
echo "second exit: $?"
if kill -0 "$SESSION_PID" 2>/dev/null; then
    echo "first session still runs"
else
    echo "first session died"
fi
"$BIN" --toggle
sleep 0.6
grim "$OUT/78-after-second-session.png"

echo "=== idle CPU and memory over five seconds ==="
kill "$PROBE_PID" 2>/dev/null
"$BIN" --quit >/dev/null 2>&1
sleep 0.8
# Open a fresh session so the idle sample is not taken during shutdown.
"$BIN" --settings "$OUT/settings.toml" --demo-apps >"$OUT/idle.log" 2>&1 &
SESSION_PID=$!
live_wait_for_session || exit 1
sleep 2

read -r _ _ _ _ _ _ _ _ _ _ _ _ _ UTIME STIME _ <"/proc/$SESSION_PID/stat"
T0=$(date +%s%N)
sleep 5
read -r _ _ _ _ _ _ _ _ _ _ _ _ _ UTIME2 STIME2 _ <"/proc/$SESSION_PID/stat"
T1=$(date +%s%N)
RSS=$(awk '/VmRSS/ {print $2}' "/proc/$SESSION_PID/status")
HZ=$(getconf CLK_TCK)
CPU=$(awk -v u1="$UTIME" -v s1="$STIME" -v u2="$UTIME2" -v s2="$STIME2" \
    -v t="$((T1-T0))" -v hz="$HZ" \
    'BEGIN { printf "%.2f", ((u2+s2)-(u1+s1))/hz/(t/1000000000)*100 }')
echo "idle_cpu_percent=$CPU rss_kib=$RSS"
printf 'idle_cpu_percent=%s rss_kib=%s\n' "$CPU" "$RSS" >"$OUT/idle.txt"

"$BIN" --quit >/dev/null 2>&1
sleep 0.8
echo "=== session log ==="
cat "$OUT/session.log"
echo "=== second session log ==="
cat "$OUT/second.log"
ls -l "$OUT"

if grep -q 'settings applied' "$OUT/session.log" \
    && grep -q 'already listening' "$OUT/second.log"; then
    echo "PASS live settings and second-session refusal"
else
    echo "FAIL a reliability check did not appear in the logs"
    exit 1
fi
