#!/usr/bin/env bash
# Check the static image configuration without a container runtime.
#
# This catches a missing session file, a wrong session command, an SDDM
# configuration that does not use Wayland, and a Containerfile that copies a
# path which does not exist. The real image build still checks the packages.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"

fail() {
    echo "FAIL $*" >&2
    exit 1
}

for path in \
    os/image/Containerfile \
    os/configs/wayland-sessions/cobalt.desktop \
    os/configs/sddm/10-cobalt.conf \
    os/configs/sysusers/cobalt.conf \
    os/configs/applications/org.cmplx.Appearance.desktop; do
    [ -f "$path" ] || fail "missing $path"
done

grep -qx 'Exec=/usr/bin/kwin_wayland --xwayland --exit-with-session=/usr/bin/cobalt-session' \
    os/configs/wayland-sessions/cobalt.desktop \
    || fail "cobalt.desktop does not start KWin with the Cobalt session"
grep -qx 'Type=Application' os/configs/wayland-sessions/cobalt.desktop \
    || fail "cobalt.desktop is not an application entry"
grep -qx 'DesktopNames=Cobalt' os/configs/wayland-sessions/cobalt.desktop \
    || fail "cobalt.desktop does not declare the Cobalt desktop name"
grep -qx 'DisplayServer=wayland' os/configs/sddm/10-cobalt.conf \
    || fail "SDDM is not configured for Wayland"
grep -qx 'g cobalt-session - -' os/configs/sysusers/cobalt.conf \
    || fail "the cobalt-session group is not declared"
grep -qx 'Exec=appearance' os/configs/applications/org.cmplx.Appearance.desktop \
    || fail "the Appearance desktop entry does not launch appearance"

# Every COPY source for os/configs must exist, so a rename fails here rather
# than in a 10-minute image build.
while read -r source; do
    [ -e "$source" ] || fail "Containerfile copies missing path $source"
done < <(sed -n 's/^COPY os\/configs\/\([^ ]*\).*$/os\/configs\/\1/p' os/image/Containerfile)

grep -q '^RUN bootc container lint$' os/image/Containerfile \
    || fail "the Containerfile does not run bootc container lint"

if command -v desktop-file-validate >/dev/null 2>&1; then
    # The session file is read by SDDM, not as an application entry.
    # `DesktopNames` is a Wayland-session extension that desktop-file-validate
    # treats as an error, so its required keys are checked explicitly above.
    desktop-file-validate os/configs/applications/org.cmplx.Appearance.desktop
else
    echo "note: desktop-file-validate is not installed; skipped entry validation"
fi

echo "PASS image configuration"
