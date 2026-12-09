# Shared setup for the live sway validation scripts. Source it, do not run it.
#
# Each run gets a private XDG_RUNTIME_DIR, so it cannot see or kill a desktop
# session the user already has. The scripts need sway, grim, wtype and a wlroots
# virtual-pointer-capable compositor. They are development tools, not tests that
# run on every platform.

set +e

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
TARGET=${CARGO_TARGET_DIR:-$ROOT/target}
BIN=$TARGET/release/cobalt-session
PROBE_BIN=$TARGET/release/cobalt-input-probe

export PATH="$HOME/.cargo/bin:$PATH"
export XDG_CURRENT_DESKTOP=sway
export GSK_RENDERER=cairo

# $1 is the directory name under out/; $2 is the settings file to use, if any.
live_prepare() {
    OUT=$ROOT/out/$1
    rm -rf "$OUT"
    mkdir -p "$OUT"
    XDG_RUNTIME_DIR=$(mktemp -d "${TMPDIR:-/tmp}/cobalt-live.XXXXXX")
    export XDG_RUNTIME_DIR
    chmod 700 "$XDG_RUNTIME_DIR"
    # Empty is not the same as unset: sway treats an empty SWAYSOCK as a path.
    unset SWAYSOCK WAYLAND_DISPLAY
    SESSION_PID=
    PROBE_PID=
    SWAY_PID=
}

live_build() {
    cd "$ROOT" || return 1
    echo "=== build ==="
    cargo build --release -p session-host --bins 2>&1 | tail -5
    return "${PIPESTATUS[0]}"
}

live_sway_config() {
    cat >"$OUT/sway.conf" <<'EOF'
output HEADLESS-1 resolution 1600x900 bg #0b0f14 solid_color
# No X11 client is used. Without this, sway aborts when Xwayland is not installed.
xwayland disable
EOF
}

live_start_sway() {
    WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
        WLR_HEADLESS_OUTPUTS=1 sway --config "$OUT/sway.conf" \
        >"$OUT/sway.log" 2>&1 &
    SWAY_PID=$!
    local i sock
    for i in $(seq 1 100); do
        sock=$(ls -t "$XDG_RUNTIME_DIR"/sway-ipc.*.sock 2>/dev/null | head -1)
        if [ -n "$sock" ]; then SWAYSOCK=$sock; break; fi
        sleep 0.1
    done
    if [ -z "$SWAYSOCK" ]; then
        echo "sway did not start"
        cat "$OUT/sway.log"
        return 1
    fi
    export SWAYSOCK
    for i in $(seq 1 100); do
        sock=$(ls -t "$XDG_RUNTIME_DIR"/wayland-* 2>/dev/null | grep -v lock | head -1)
        if [ -n "$sock" ]; then
            export WAYLAND_DISPLAY
            WAYLAND_DISPLAY=$(basename "$sock")
            break
        fi
        sleep 0.1
    done
    if [ -z "$WAYLAND_DISPLAY" ]; then
        echo "sway created no Wayland socket"
        return 1
    fi
    echo "swaysock=$SWAYSOCK display=$WAYLAND_DISPLAY runtime=$XDG_RUNTIME_DIR"
}

live_wait_for_session() {
    local i
    for i in $(seq 1 150); do
        [ -S "$XDG_RUNTIME_DIR/cobalt-session.sock" ] && return 0
        sleep 0.1
    done
    echo "session socket did not appear"
    return 1
}

live_start_session() {
    "$BIN" --demo-apps "$@" >"$OUT/session.log" 2>&1 &
    SESSION_PID=$!
    live_wait_for_session
}

live_start_probe() {
    coproc PROBE { "$PROBE_BIN" 2>"$OUT/probe.log"; }
    POINTER_FD=${PROBE[1]}
    read -r -t 10 READY <&"${PROBE[0]}"
    echo "probe ready: $READY"
    if [ "$READY" != "ready" ]; then
        cat "$OUT/probe.log"
        return 1
    fi
}

live_send() {
    printf '%s\n' "$1" >&"$POINTER_FD"
    sleep "${2:-0.4}"
}

live_cleanup() {
    [ -n "${BIN:-}" ] && "$BIN" --quit >/dev/null 2>&1
    [ -n "$PROBE_PID" ] && kill "$PROBE_PID" 2>/dev/null
    [ -n "${SESSION_PID:-}" ] && kill "$SESSION_PID" 2>/dev/null
    if [ -n "${SWAY_PID:-}" ]; then
        swaymsg exit >/dev/null 2>&1
        kill "$SWAY_PID" 2>/dev/null
        wait "$SWAY_PID" 2>/dev/null
    fi
    [ -n "${XDG_RUNTIME_DIR:-}" ] && [ -d "$XDG_RUNTIME_DIR" ] && rm -rf "$XDG_RUNTIME_DIR"
    return 0
}
