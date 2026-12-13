#!/usr/bin/env bash
# Page and dialog parity: opens one of the editor's dialogs over the page
# fixture (parity/pages/macro.json) in the GPUI shell, in a headless KWin,
# and the same dialog in Qt through blockwork-qt's QML test runner, then
# compares the dialog's box in both. Usage:
#   blockwork-gpui/parity/dialogs.sh <out-dir> <page> [dark|light]
# Pages: schedule[:<cron>], app_selector, launch_options, signals,
# rename_signal, variable, list, dict, rename_variable, globals,
# signal_picker, set_value, language, controller, usb, model, native_ui.
# The pickers answer from parity/fixtures/devices.json. Build blockwork-gpui and the daemon in debug
# first (PARITY_DAEMON names another daemon binary). Needs kwin_wayland,
# spectacle, dbus-run-session, qmltestrunner and Python 3 with numpy and
# Pillow. PARITY_MIN_SSIM (default 0.9) fails the run below that score.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
page="$2"
scheme="${3:-dark}"
settle="${PARITY_SETTLE:-6}"
name="${page%%:*}"
fixture="$here/pages/macro.json"
gpui="$root/blockwork-gpui/target/debug/blockwork-gpui"
daemon="${PARITY_DAEMON:-$root/target/debug/blockwork-daemon}"
for bin in "$gpui" "$daemon"; do
    [[ -x $bin ]] || { echo "missing $bin: build it first" >&2; exit 1; }
done
cp "$daemon" "$(dirname "$gpui")/blockwork-daemon"

cleanup() {
    for _ in 1 2 3 4 5; do
        fusermount -u "$1/r/doc" 2>/dev/null || true
        fusermount -u "$1/r/gvfs" 2>/dev/null || true
        rm -rf "$1" 2>/dev/null && return
        sleep 1
    done
}

# Short: the daemon socket path has a length limit.
state="$(mktemp -d /tmp/bwg.XXXXXX)"
mkdir -p "$state/config/Blockwork/macros" "$state/data" "$state/cache" "$state/home"
mkdir -m 700 "$state/r"
cp "$fixture" "$state/config/Blockwork/macros/pages.json"
python3 "$here/pages/pages.py" apps "$state/apps.json"
printf '{"onboarding_done":true,"selected_macro_id":"pages-macro","color_scheme":"%s","animation_speed":0,"palette_layout":"rail","language":"en","clock_format":"24h"}\n' \
    "$scheme" > "$state/config/Blockwork/settings.json"
case "$name" in
    rename_signal) open="rename_signal:ready" ;;
    rename_variable) open="rename_variable:score" ;;
    signal_picker) open="signal_picker:ready" ;;
    set_value) open="set_value:score" ;;
    native_ui) open="native_ui:Files" ;;
    usb) open="usb:0781:5583" ;;
    *) open="$page" ;;
esac
cat > "$state/session" <<SESSION
#!/usr/bin/env bash
BLOCKWORK_GPUI_OPEN='$open' BLOCKWORK_GPUI_APPS="$state/apps.json" BLOCKWORK_GPUI_DEVICES="$here/fixtures/devices.json" "$gpui" > "$state/app.log" 2>&1 &
app=\$!
sleep $settle
spectacle --background --nonotify --activewindow --output "$out/gpui-$name-$scheme.png" > "$state/spectacle.log" 2>&1 || true
kill \$app 2>/dev/null || true
wait \$app 2>/dev/null || true
"$here/stop_own.sh" "$state/r" "$(dirname "$gpui")/blockwork-daemon"
SESSION
chmod 700 "$state/session"
(
    cd "$state"
    export HOME="$state/home" XDG_CONFIG_HOME="$state/config" XDG_DATA_HOME="$state/data"
    export XDG_CACHE_HOME="$state/cache" XDG_RUNTIME_DIR="$state/r"
    export XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 XDG_SESSION_TYPE=wayland
    export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 LANG=en_US.UTF-8
    unset DISPLAY WAYLAND_DISPLAY
    dbus-run-session -- kwin_wayland --virtual --no-lockscreen --no-global-shortcuts \
        --no-kactivities --width 1600 --height 1100 --exit-with-session "$state/session" \
        > "$state/kwin.log" 2>&1 || true
)
if [[ ! -s $out/gpui-$name-$scheme.png ]]; then
    echo "no GPUI screenshot; logs:" >&2
    tail -n 20 "$state/kwin.log" "$state/app.log" "$state/spectacle.log" >&2 || true
    cleanup "$state"
    exit 1
fi
if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi

# The Qt page is the GPUI window's size less its frame shadow.
read -r width height < <(python3 -c '
import sys
from PIL import Image
w, h = Image.open(sys.argv[1]).size
print(w - 2 * int(sys.argv[2]), h - 2 * int(sys.argv[2]))' "$out/gpui-$name-$scheme.png" "${PARITY_SHADOW:-18}")
python3 "$here/pages/pages.py" qt "$open" "$scheme" "$out/qt-$name-$scheme.png" "$width" "$height"
metrics="$(python3 "$here/pages/pages.py" compare "$out/qt-$name-$scheme.png" "$out/gpui-$name-$scheme.png" "$out/$name-$scheme")"
echo "$metrics"
python3 - "$metrics" "${PARITY_MIN_SSIM:-0.9}" <<'PY'
import json, sys
m = json.loads(sys.argv[1])
if m["ssim"] < float(sys.argv[2]):
    sys.exit(f"SSIM {m['ssim']} is under {sys.argv[2]}: see the side-by-side image")
PY
