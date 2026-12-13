#!/usr/bin/env bash
# Overlay parity: the recording overlay's card in the GPUI shell (previewed
# through BLOCKWORK_GPUI_OPEN=recording:<phase>, in a headless KWin) and in Qt
# (through blockwork-qt's QML test runner), compared card to card. Usage:
#   blockwork-gpui/parity/overlays.sh <out-dir> <countdown|active> [dark|light]
# The pickers open their own windows; check those with the pick:<what> opens.
# Needs the same builds and tools as dialogs.sh. PARITY_MIN_SSIM (default 0.85,
# text antialiasing alone costs about 0.1) fails the run below that score.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
phase="$2"
scheme="${3:-dark}"
settle="${PARITY_SETTLE:-6}"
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
cp "$here/pages/macro.json" "$state/config/Blockwork/macros/pages.json"
printf '{"onboarding_done":true,"selected_macro_id":"pages-macro","color_scheme":"%s","animation_speed":0,"palette_layout":"rail","language":"en","clock_format":"24h"}\n' \
    "$scheme" > "$state/config/Blockwork/settings.json"
cat > "$state/session" <<SESSION
#!/usr/bin/env bash
BLOCKWORK_GPUI_OPEN='recording:$phase' "$gpui" > "$state/app.log" 2>&1 &
app=\$!
sleep $settle
spectacle --background --nonotify --activewindow --output "$out/gpui-recording-$phase-$scheme.png" > "$state/spectacle.log" 2>&1 || true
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
if [[ ! -s $out/gpui-recording-$phase-$scheme.png ]]; then
    echo "no GPUI screenshot; logs:" >&2
    tail -n 20 "$state/kwin.log" "$state/app.log" "$state/spectacle.log" >&2 || true
    cleanup "$state"
    exit 1
fi
if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi

python3 "$here/overlays/overlays.py" qt "$phase" "$scheme" "$out/qt-recording-$phase-$scheme.png"
metrics="$(python3 "$here/overlays/overlays.py" compare "$out/qt-recording-$phase-$scheme.png" \
    "$out/gpui-recording-$phase-$scheme.png" "$out/recording-$phase-$scheme")"
echo "$metrics"
python3 - "$metrics" "${PARITY_MIN_SSIM:-0.85}" <<'PY'
import json, sys
m = json.loads(sys.argv[1])
if m["ssim"] < float(sys.argv[2]):
    sys.exit(f"SSIM {m['ssim']} is under {sys.argv[2]}: see the side-by-side image")
PY
