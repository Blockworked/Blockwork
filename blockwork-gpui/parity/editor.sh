#!/usr/bin/env bash
# Editor page parity: opens the same macro (PARITY_MACRO, default the
# editor baseline) in the Qt app and in the GPUI
# shell, each in its own headless KWin, screenshots the window and compares
# the two with blockstitch's compare.py. Usage:
#   blockwork-gpui/parity/editor.sh <out-dir> [dark|light]
# Build first: `cargo build -p blockwork-daemon -p blockwork-qt` in the
# Blockwork root and `cargo build` in blockwork-gpui. Needs kwin_wayland,
# spectacle, dbus-run-session and Python 3 with numpy and Pillow.
# PARITY_MIN_SSIM (default 0.9) fails the run below that score.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
scheme="${2:-dark}"
settle="${PARITY_SETTLE:-6}"
compare="$root/../blockstitch/tests/parity/compare.py"
# The editor baseline macro: loops, branches, a try block and variables.
fixture="${PARITY_MACRO:-$root/blockwork-model/tests/fixtures/editor-baseline/macro.json}"
fixture_id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$fixture")"
qt="$root/target/debug/blockwork"
gpui="$root/blockwork-gpui/target/debug/blockwork-gpui"
daemon="$root/target/debug/blockwork-daemon"
for bin in "$qt" "$gpui" "$daemon"; do
    [[ -x $bin ]] || { echo "missing $bin: build it first" >&2; exit 1; }
done
[[ -f $compare ]] || { echo "missing $compare: check out blockstitch next to Blockwork" >&2; exit 1; }

# The GPUI shell starts the daemon next to it.
cp "$daemon" "$(dirname "$gpui")/blockwork-daemon"

# The session's portals may still hold FUSE mounts in the runtime dir.
cleanup() {
    for _ in 1 2 3 4 5; do
        fusermount -u "$1/r/doc" 2>/dev/null || true
        fusermount -u "$1/r/gvfs" 2>/dev/null || true
        rm -rf "$1" 2>/dev/null && return
        sleep 1
    done
}

shoot() {
    local name="$1" app="$2"
    local state
    # Short: the daemon socket path has a length limit.
    state="$(mktemp -d /tmp/bwp.XXXXXX)"
    mkdir -p "$state/config/Blockwork/macros" "$state/data" "$state/cache" "$state/home"
    mkdir -m 700 "$state/r"
    cp "$fixture" "$state/config/Blockwork/macros/parity.json"
    printf '{"onboarding_done":true,"selected_macro_id":"%s","color_scheme":"%s","animation_speed":0,"palette_layout":"rail","language":"en"}\n' \
        "$fixture_id" "$scheme" > "$state/config/Blockwork/settings.json"
    cat > "$state/session" <<SESSION
#!/usr/bin/env bash
"$app" > "$state/app.log" 2>&1 &
app=\$!
sleep $settle
spectacle --background --nonotify --activewindow --output "$out/$name.png" > "$state/spectacle.log" 2>&1 || true
kill \$app 2>/dev/null || true
wait \$app 2>/dev/null || true
"$here/stop_own.sh" "$state/r" "$(dirname "$app")/blockwork-daemon"
SESSION
    chmod 700 "$state/session"
    (
        cd "$state"
        export HOME="$state/home" XDG_CONFIG_HOME="$state/config" XDG_DATA_HOME="$state/data"
        export XDG_CACHE_HOME="$state/cache" XDG_RUNTIME_DIR="$state/r"
        export XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 XDG_SESSION_TYPE=wayland
        export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 QT_QPA_PLATFORM=wayland LANG=en_US.UTF-8
        unset DISPLAY WAYLAND_DISPLAY
        dbus-run-session -- kwin_wayland --virtual --no-lockscreen --no-global-shortcuts \
            --no-kactivities --width 1600 --height 1100 --exit-with-session "$state/session" \
            > "$state/kwin.log" 2>&1 || true
    )
    if [[ ! -s $out/$name.png ]]; then
        echo "no $name screenshot; logs:" >&2
        tail -n 20 "$state/kwin.log" "$state/app.log" "$state/spectacle.log" >&2 || true
        cleanup "$state"
        exit 1
    fi
    if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi
}

shoot "qt-$scheme" "$qt"
shoot "gpui-$scheme" "$gpui"
metrics="$(python3 "$compare" "$out/qt-$scheme.png" "$out/gpui-$scheme.png" "$out/editor-$scheme")"
echo "$metrics"
python3 - "$metrics" "${PARITY_MIN_SSIM:-0.9}" <<'PY'
import json, sys
m = json.loads(sys.argv[1])
if m["ssim"] < float(sys.argv[2]):
    sys.exit(f"SSIM {m['ssim']} is under {sys.argv[2]}: see the side-by-side image")
PY
