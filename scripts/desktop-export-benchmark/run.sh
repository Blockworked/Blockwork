#!/usr/bin/env bash
set -euo pipefail

fixture=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$fixture/../.." && pwd)

if [[ ${1:-} != --inside ]]; then
    repeats=${1:-3}
    if [[ $# -gt 1 || ! $repeats =~ ^([1-9]|[1-4][0-9]|50)$ ]]; then
        echo "Usage: $0 [repetitions (1-50)]" >&2
        exit 2
    fi
    for dependency in cargo cc dbus-daemon dbus-run-session gdbus kdotool kwin_wayland pkg-config timeout; do
        command -v "$dependency" >/dev/null || { echo "Install $dependency to run this benchmark." >&2; exit 2; }
    done
    pkg-config --exists gtk+-3.0 || { echo 'Install GTK 3 development headers to run this benchmark.' >&2; exit 2; }
    cd "$root"
    build_dir=$(realpath -m "${CARGO_TARGET_DIR:-$root/target}")
    cargo build --locked --target-dir "$build_dir" -p blockwork-core --no-default-features --example desktop_export_benchmark

    state=$(mktemp -d /tmp/blockwork-export.XXXXXX)
    echo "Desktop export benchmark artifacts: $state" >&2
    mkdir -m 700 "$state/runtime" "$state/config" "$state/data" "$state/cache" "$state/runs"
    # pkg-config returns separate compiler arguments.
    # shellcheck disable=SC2046
    cc -Wall -Wextra -Werror "$fixture/target.c" -o "$state/target" $(pkg-config --cflags --libs gtk+-3.0)

    exec env -u DISPLAY -u WAYLAND_SOCKET -u DBUS_SESSION_BUS_ADDRESS -u DBUS_SESSION_BUS_PID \
        -u AT_SPI_BUS_ADDRESS -u NO_AT_BRIDGE -u SESSION_MANAGER -u HYPRLAND_INSTANCE_SIGNATURE \
        -u SWAYSOCK -u GTK_MODULES -u LD_PRELOAD -u XAUTHORITY \
        BLOCKWORK_EXPORT_FIXTURE_STATE="$state" \
        XDG_RUNTIME_DIR="$state/runtime" XDG_CONFIG_HOME="$state/config" \
        XDG_DATA_HOME="$state/data" XDG_CACHE_HOME="$state/cache" \
        XDG_CURRENT_DESKTOP=KDE XDG_SESSION_TYPE=wayland WAYLAND_DISPLAY=wayland-blockwork-export \
        QT_QPA_PLATFORM=wayland GDK_BACKEND=wayland GSETTINGS_BACKEND=memory GIO_USE_VFS=local \
        dbus-run-session -- "$0" --inside "$build_dir/debug/examples/desktop_export_benchmark" "$repeats"
fi

state=${BLOCKWORK_EXPORT_FIXTURE_STATE:?Run without --inside to start a private session.}
[[ ${XDG_RUNTIME_DIR:-} == "$state/runtime" && ! -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]
# The private session has no systemd user manager to activate a D-Bus broker.
export AT_SPI_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/accessibility"
cat >"$state/accessibility.conf" <<CONFIG
<busconfig>
    <type>accessibility</type>
    <listen>$AT_SPI_BUS_ADDRESS</listen>
    <auth>EXTERNAL</auth>
    <servicedir>/usr/share/dbus-1/accessibility-services</servicedir>
    <policy context="default">
        <allow send_destination="*"/>
        <allow receive_sender="*"/>
        <allow own="*"/>
    </policy>
</busconfig>
CONFIG
dbus-daemon --nofork --config-file="$state/accessibility.conf" >"$state/accessibility.log" 2>&1 &
a11y=$!
kwin_wayland --virtual --no-lockscreen --no-kactivities --no-global-shortcuts \
    --width 1024 --height 768 --socket "$WAYLAND_DISPLAY" >"$state/kwin.log" 2>&1 &
kwin=$!
cleanup() {
    kill "$kwin" "$a11y" 2>/dev/null || true
    wait "$kwin" "$a11y" 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

ready=
kwin_script() {
    local method=$1
    shift
    gdbus call --timeout 2 --session --dest org.kde.KWin --object-path /Scripting \
        --method "org.kde.kwin.Scripting.$method" "$@"
}
for ((attempt = 0; attempt < 50; attempt++)); do
    if [[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]] &&
        kwin_script isScriptLoaded blockwork-export-observer >/dev/null 2>&1; then
        ready=1
        break
    fi
    kill -0 "$kwin" 2>/dev/null || break
    sleep 0.1
done
[[ $ready ]] || { echo "Private KWin session did not start. See $state/kwin.log." >&2; exit 1; }
kwin_script loadScript "$fixture/focus.js" blockwork-export-observer >/dev/null
kwin_script start >/dev/null
gdbus call --timeout 3 --address "$AT_SPI_BUS_ADDRESS" --dest org.a11y.atspi.Registry \
    --object-path /org/a11y/atspi/accessible/root --method org.a11y.atspi.Accessible.GetChildren >/dev/null

timeout --kill-after=4s "$(($3 * 65 + 10))s" "$2" "$state/runs" "$state/target" "$3"
