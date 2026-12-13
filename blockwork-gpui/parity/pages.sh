#!/usr/bin/env bash
# G7 page parity: opens one page in the Qt app (driven with KWin's fake input)
# and in the GPUI shell (through BLOCKWORK_GPUI_OPEN), each in its own headless
# KWin, against a local stand-in for the Community site, and compares the two
# captures with blockstitch's compare.py. Usage:
#   blockwork-gpui/parity/pages.sh <page> <out-dir> [dark|light]
# Pages: block_library, community, window_designer, inspector.
# Build as for editor.sh, plus `cargo build` in parity/fake-input.
# PARITY_MIN_SSIM (default 0.9) fails the run below that score.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
name="$1"
out="$(mkdir -p "$2" && cd "$2" && pwd)"
scheme="${3:-dark}"
settle="${PARITY_SETTLE:-6}"
compare="$root/../blockstitch/tests/parity/compare.py"
fixture="$root/blockwork-model/tests/fixtures/editor-baseline/macro.json"
# Clicks in screen pixels: the 1600 x 1100 screen centres the Qt window.
case "$name" in
    block_library) steps=(click 207 655 wait 400 click 412 234 wait 1500 move 1590 1090) ;;
    community) steps=(click 375 133 wait 800 click 507 687 wait 1500 move 1590 1090) ;;
    window_designer)
        fixture="$here/fixtures/window-designer.json"
        steps=(click 1093 675 wait 1000 move 1590 1090) ;;
    inspector) steps=(click 521 133 wait 800 click 571 481 wait 800 move 1000 400 wait 1000) ;;
    *) echo "unknown page $name" >&2; exit 2 ;;
esac
fixture_id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$fixture")"
qt="$root/target/debug/blockwork"
gpui="$root/blockwork-gpui/target/debug/blockwork-gpui"
daemon="$root/target/debug/blockwork-daemon"
fake="$here/fake-input/target/debug/fake-input"
for bin in "$qt" "$gpui" "$daemon" "$fake"; do
    [[ -x $bin ]] || { echo "missing $bin: build it first" >&2; exit 1; }
done
[[ -f $compare ]] || { echo "missing $compare: check out blockstitch next to Blockwork" >&2; exit 1; }
cp "$daemon" "$(dirname "$gpui")/blockwork-daemon"

cleanup() {
    for _ in 1 2 3 4 5; do
        fusermount -u "$1/r/doc" 2>/dev/null || true
        fusermount -u "$1/r/gvfs" 2>/dev/null || true
        rm -rf "$1" 2>/dev/null && return
        sleep 1
    done
}

# shoot <capture> <app> <drive: 1 for fake input>
shoot() {
    local capture="$1" app="$2" drive="$3" state mock
    state="$(mktemp -d /tmp/bwp.XXXXXX)"
    mkdir -p "$state/config/Blockwork/macros" "$state/data" "$state/cache" "$state/home"
    mkdir -m 700 "$state/r"
    cp "$fixture" "$state/config/Blockwork/macros/parity.json"
    printf '{"onboarding_done":true,"selected_macro_id":"%s","color_scheme":"%s","animation_speed":0,"palette_layout":"rail","language":"en"}\n' \
        "$fixture_id" "$scheme" > "$state/config/Blockwork/settings.json"
    python3 "$here/mock_site.py" "$state/port" & mock=$!
    for _ in $(seq 50); do [[ -s $state/port ]] && break; sleep 0.1; done
    local driver=""
    [[ $drive == 1 ]] && driver="\"$fake\" ${steps[*]} > \"$state/fake.log\" 2>&1 || true; sleep 1.5"
    cat > "$state/session" <<SESSION
#!/usr/bin/env bash
"$app" > "$state/app.log" 2>&1 &
app=\$!
sleep $settle
$driver
spectacle --background --nonotify --activewindow --output "$out/$capture.png" > "$state/spectacle.log" 2>&1 || true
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
        export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 KWIN_WAYLAND_NO_PERMISSION_CHECKS=1
        export QT_QPA_PLATFORM=wayland LANG=en_US.UTF-8
        export BLOCKWORK_COMMUNITY_URL="http://127.0.0.1:$(cat "$state/port")" BLOCKWORK_GPUI_OPEN="$name"
        unset DISPLAY WAYLAND_DISPLAY
        dbus-run-session -- kwin_wayland --virtual --no-lockscreen --no-global-shortcuts \
            --no-kactivities --width 1600 --height 1100 --exit-with-session "$state/session" \
            > "$state/kwin.log" 2>&1 || true
    )
    kill "$mock" 2>/dev/null || true
    if [[ ! -s $out/$capture.png ]]; then
        echo "no $capture screenshot; logs:" >&2
        tail -n 20 "$state/kwin.log" "$state/app.log" "$state/spectacle.log" >&2 || true
        cleanup "$state"
        exit 1
    fi
    if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi
}

shoot "$name-qt-$scheme" "$qt" 1
shoot "$name-gpui-$scheme" "$gpui" 0
metrics="$(python3 "$compare" "$out/$name-qt-$scheme.png" "$out/$name-gpui-$scheme.png" "$out/$name-$scheme")"
echo "$metrics"
python3 - "$metrics" "${PARITY_MIN_SSIM:-0.9}" <<'PY'
import json, sys
m = json.loads(sys.argv[1])
if m["ssim"] < float(sys.argv[2]):
    sys.exit(f"SSIM {m['ssim']} is under {sys.argv[2]}: see the side-by-side image")
PY
