#!/usr/bin/env bash
# Page and dialog parity: opens one of the editor's dialogs over the page
# fixture (parity/pages/macro.json) in the GPUI shell, in a headless KWin,
# and the same dialog in Qt through blockwork-qt's QML test runner, then
# compares the dialog's box in both. Usage:
#   blockwork-gpui/parity/dialogs.sh <out-dir> <page> [dark|light]
# Pages: schedule[:<cron>], app_selector, launch_options, signals,
# rename_signal, variable, list, dict, rename_variable, globals,
# signal_picker, set_value, language, controller, usb, model, native_ui.
# schedule_apply, schedule_canvas and schedule_custom verify saved edits.
# The pickers answer from parity/fixtures/devices.json. Build blockwork-gpui and the daemon in debug
# first (PARITY_DAEMON names another debug daemon binary).
# PARITY_STEPS_FILE replays fake-input arguments (one per line) after
# the baseline capture. Use PARITY_KEEP=1 to inspect the resulting profile.
# Needs kwin_wayland,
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
gpui="$root/target/debug/blockwork-gpui"
daemon="$(realpath -m "${PARITY_DAEMON:-$root/target/debug/blockwork-daemon}")"
fake="$here/fake-input/target/debug/fake-input"
steps_file="${PARITY_STEPS_FILE:-}"
for bin in "$gpui" "$daemon"; do
    [[ -x $bin ]] || { echo "missing $bin: build it first" >&2; exit 1; }
done
if [[ -n $steps_file || $name == schedule_apply || $name == schedule_canvas || $name == schedule_custom ]]; then
    [[ -x $fake ]] || { echo "missing $fake: build it first" >&2; exit 1; }
fi
if [[ -n $steps_file ]]; then steps_file="$(realpath -e "$steps_file")"; fi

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
macro="$state/config/Blockwork/macros/pages-macro.json"
cp "$fixture" "$macro"
python3 "$here/pages/pages.py" apps "$state/apps.json"
printf '{"onboarding_done":true,"selected_macro_id":"pages-macro","color_scheme":"%s","animation_speed":0,"palette_layout":"rail","language":"en","clock_format":"24h"}\n' \
    "$scheme" > "$state/config/Blockwork/settings.json"
before_capture=true
expected_schedule=""
case "$name" in
    schedule_apply|schedule_canvas)
        open=schedule
        if [[ $name == schedule_canvas ]]; then
            before_capture="$(printf '%q ' "$fake" click 1045 845 move 1590 1090 wait 300)"
        fi
        expected_schedule="0 9 * * sat,sun"
        steps_file="$state/schedule.steps"
        printf '%s\n' click 767 559 click 917 750 > "$steps_file" ;;
    schedule_custom)
        open="schedule:0 0 1 1 *"
        expected_schedule="0 6 2 1 *"
        steps_file="$state/schedule.steps"
        printf '%s\n' press 29 key 30 release 29 text "$expected_schedule" key 28 > "$steps_file" ;;
    rename_signal) open="rename_signal:ready" ;;
    rename_variable) open="rename_variable:score" ;;
    signal_picker) open="signal_picker:ready" ;;
    set_value) open="set_value:score" ;;
    native_ui) open="native_ui:Files" ;;
    usb) open="usb:0781:5583" ;;
    *) open="$page" ;;
esac
gpui_open="$open"
if [[ $name == schedule_canvas ]]; then gpui_open=""; fi
cat > "$state/session" <<SESSION
#!/usr/bin/env bash
set -e
"$daemon" --background > "$state/daemon.log" 2>&1 &
daemon=\$!
stop() {
    if [[ -n \${app:-} ]]; then
        kill "\$app" 2>/dev/null || true
        wait "\$app" 2>/dev/null || true
    fi
    kill "\$daemon" 2>/dev/null || true
    wait "\$daemon" 2>/dev/null || true
}
trap stop EXIT
socket="$state/r/blockwork/daemon-dev.sock"
for _ in {1..100}; do
    [[ -S "\$socket" ]] && break
    sleep 0.1
done
[[ -S "\$socket" ]]
BLOCKWORK_GPUI_OPEN=$(printf '%q' "$gpui_open") BLOCKWORK_GPUI_APPS="$state/apps.json" BLOCKWORK_GPUI_DEVICES="$here/fixtures/devices.json" "$gpui" > "$state/app.log" 2>&1 &
app=\$!
sleep $settle
$before_capture > "$state/fake.log" 2>&1
spectacle --background --nonotify --activewindow --output "$state/before.png" > "$state/spectacle.log" 2>&1
if [[ -n $(printf '%q' "$steps_file") ]]; then
    mapfile -t steps < $(printf '%q' "$steps_file")
    "$fake" "\${steps[@]}" >> "$state/fake.log" 2>&1
    sleep 1
    spectacle --background --nonotify --activewindow --output "$state/after.png" >> "$state/spectacle.log" 2>&1
fi
touch "$state/done"
SESSION
chmod 700 "$state/session"
(
    cd "$state"
    export HOME="$state/home" XDG_CONFIG_HOME="$state/config" XDG_DATA_HOME="$state/data"
    export XDG_CACHE_HOME="$state/cache" XDG_RUNTIME_DIR="$state/r" XDG_STATE_HOME="$state/data/state"
    export XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 XDG_SESSION_TYPE=wayland
    export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 LANG=en_US.UTF-8
    unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
    dbus-run-session -- kwin_wayland --virtual --no-lockscreen --no-global-shortcuts \
        --no-kactivities --width 1600 --height 1100 --exit-with-session "$state/session" \
        > "$state/kwin.log" 2>&1 || true
)
if [[ ! -f $state/done || ! -s $state/before.png || ( -n $steps_file && ! -s $state/after.png ) ]]; then
    echo "GPUI capture or replay failed; logs:" >&2
    tail -n 20 "$state/kwin.log" "$state/daemon.log" "$state/app.log" "$state/spectacle.log" "$state/fake.log" >&2 || true
    if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi
    exit 1
fi
mv "$state/before.png" "$out/gpui-$name-$scheme.png"
if [[ -n $steps_file ]]; then
    mv "$state/after.png" "$out/gpui-$name-$scheme-after.png"
fi
saved=0
if [[ -n $expected_schedule ]]; then
    python3 - "$macro" "$expected_schedule" <<'PY' || saved=$?
import json, sys
with open(sys.argv[1]) as source:
    macro = json.load(source)
timer = next(s for s in macro["strands"] if s["id"] == "timer")
expression = timer["instructions"][0]["kind"]["WhenCron"]["value"]
if expression != sys.argv[2]:
    sys.exit(f"Expected {sys.argv[2]!r}, found {expression!r}")
print(f"Saved schedule {expression!r}")
PY
fi
if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi
if (( saved )); then exit "$saved"; fi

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
