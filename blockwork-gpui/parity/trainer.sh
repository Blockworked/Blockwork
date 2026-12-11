#!/usr/bin/env bash
# Page parity for the onboarding page and the detector trainer: sets up the
# same scene in the Qt app and the GPUI shell, each in its own headless
# KWin, and compares the two screenshots with blockstitch's compare.py.
# Usage:
#   blockwork-gpui/parity/trainer.sh <out-dir> [dark|light] [scene...]
# Scenes: onboarding, trainer-empty, trainer-projects, trainer-review and
# trainer-approved (all by default). Builds and tools as editor.sh needs.
# Prints one JSON line per scene and fails if any is under PARITY_MIN_SSIM.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
scheme="${2:-dark}"
shift $(( $# < 2 ? $# : 2 ))
scenes=("$@")
[[ ${#scenes[@]} -gt 0 ]] || scenes=(onboarding trainer-empty trainer-projects trainer-review trainer-approved)
settle="${PARITY_SETTLE:-6}"
compare="$root/../blockstitch/tests/parity/compare.py"
fixture="$root/blockwork-model/tests/fixtures/editor-baseline/macro.json"
fixture_id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$fixture")"
qt="$root/target/debug/blockwork"
gpui="$root/blockwork-gpui/target/debug/blockwork-gpui"
daemon="$root/target/debug/blockwork-daemon"
for bin in "$qt" "$gpui" "$daemon"; do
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

shoot() {
    local scene="$1" name="$2" app="$3"
    local state onboarding=true project="" calls=()
    state="$(mktemp -d /tmp/bwt.XXXXXX)"
    mkdir -p "$state/config/Blockwork/macros" "$state/data" "$state/cache" "$state/home"
    mkdir -m 700 "$state/r"
    cp "$fixture" "$state/config/Blockwork/macros/parity.json"
    case $scene in
        onboarding) onboarding=false ;;
        trainer-*)
            project="$(python3 "$here/trainer_fixture.py" "$state/config" "$scene")"
            calls=(open_detector_trainer)
            [[ -z $project ]] || calls+=("detector_open_project={\"path\": \"$project\"}")
            ;;
        *) echo "unknown scene $scene" >&2; exit 1 ;;
    esac
    printf '{"onboarding_done":%s,"selected_macro_id":"%s","color_scheme":"%s","animation_speed":0,"palette_layout":"rail","language":"en"}\n' \
        "$onboarding" "$fixture_id" "$scheme" > "$state/config/Blockwork/settings.json"
    local drive=""
    if [[ ${#calls[@]} -gt 0 ]]; then
        drive="python3 '$here/drive.py'"
        for call in "${calls[@]}"; do drive+=" $(printf '%q' "$call")"; done
    fi
    cat > "$state/session" <<SESSION
#!/usr/bin/env bash
# A daemon of its own, so a page set up before the app connects stays.
"$(dirname "$app")/blockwork-daemon" --background > "$state/daemon.log" 2>&1 &
daemon=\$!
${drive:-true} > "$state/drive.log" 2>&1
"$app" > "$state/app.log" 2>&1 &
app=\$!
sleep $settle
spectacle --background --nonotify --activewindow --output "$out/$name.png" > "$state/spectacle.log" 2>&1 || true
kill \$app 2>/dev/null || true
wait \$app 2>/dev/null || true
kill \$daemon 2>/dev/null || true
wait \$daemon 2>/dev/null || true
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
        tail -n 20 "$state/kwin.log" "$state/drive.log" "$state/app.log" "$state/spectacle.log" >&2 || true
        cleanup "$state"
        exit 1
    fi
    if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi
}

failed=0
for scene in "${scenes[@]}"; do
    shoot "$scene" "$scene-qt-$scheme" "$qt"
    shoot "$scene" "$scene-gpui-$scheme" "$gpui"
    metrics="$(python3 "$compare" "$out/$scene-qt-$scheme.png" "$out/$scene-gpui-$scheme.png" "$out/$scene-$scheme")"
    echo "{\"scene\": \"$scene\", \"scheme\": \"$scheme\", \"metrics\": $metrics}"
    python3 - "$metrics" "${PARITY_MIN_SSIM:-0.9}" <<'PY' || failed=1
import json, sys
m = json.loads(sys.argv[1])
if m["ssim"] < float(sys.argv[2]):
    sys.exit(f"SSIM {m['ssim']} is under {sys.argv[2]}: see the side-by-side image")
PY
done
exit $failed
