#!/usr/bin/env bash
# Prompt parity: shows the same request (parity/prompts/<scene>.json) with
# the Qt `blockwork --prompt` and `blockwork-gpui --prompt`, each in its own
# headless KWin, captures the screen, crops to the dialog and compares the
# two with blockstitch's compare.py. With PROMPT_INPUT set to fake-input
# steps (screen pixels), both get the same input and their stdout replies
# must match; PROMPT_SHOT_AFTER=1 captures after the input. Usage:
#   blockwork-gpui/parity/prompts.sh <out-dir> [dark|light] [scene...]
# Scenes default to every fixture. Build the Qt app (PARITY_QT, default
# ../target/debug/blockwork) and this crate first; input needs fake-input.
# PARITY_MIN_SSIM (default 0.9) fails the run below that score.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
scheme="${2:-dark}"
shift 2 || shift $#
scenes=("$@")
if [[ ${#scenes[@]} -eq 0 ]]; then
    for f in "$here"/prompts/*.json; do scenes+=("$(basename "$f" .json)"); done
fi
settle="${PARITY_SETTLE:-4}"
compare="$root/../blockstitch/tests/parity/compare.py"
qt="${PARITY_QT:-$root/target/debug/blockwork}"
gpui="$root/blockwork-gpui/target/debug/blockwork-gpui"
fake="$here/fake-input/target/debug/fake-input"
for bin in "$qt" "$gpui"; do
    [[ -x $bin ]] || { echo "missing $bin: build it first" >&2; exit 1; }
done
[[ -f $compare ]] || { echo "missing $compare: check out blockstitch next to Blockwork" >&2; exit 1; }

cleanup() {
    for _ in 1 2 3 4 5; do
        fusermount -u "$1/r/doc" 2>/dev/null || true
        rm -rf "$1" 2>/dev/null && return
        sleep 1
    done
}

# shoot <name> <app> <request file>: screenshot in $out/<name>.png, replies in $out/<name>.out
shoot() {
    local name="$1" app="$2" request="$3" state driver=""
    state="$(mktemp -d /tmp/bwq.XXXXXX)"
    mkdir -p "$state/config/Blockwork" "$state/data" "$state/cache" "$state/home"
    mkdir -m 700 "$state/r"
    printf '{"onboarding_done":true,"color_scheme":"%s","animation_speed":0,"language":"en"}\n' \
        "$scheme" > "$state/config/Blockwork/settings.json"
    # Desktop entries and the icon as the install scripts put them, so KWin
    # draws an installed app's title bar icon.
    install -Dm644 "$root/res/blockwork.desktop" "$state/data/applications/com.blockworked.Blockwork.desktop"
    install -Dm644 "$root/res/blockwork-gpui.desktop" "$state/data/applications/com.blockworked.Blockwork.GPUI.desktop"
    install -Dm644 "$root/res/icons/blockwork.png" "$state/data/icons/hicolor/512x512/apps/blockwork.png"
    python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1]))))' "$request" > "$state/request"
    if [[ -n ${PROMPT_INPUT:-} ]]; then
        [[ -x $fake ]] || { echo "missing $fake: cargo build in parity/fake-input" >&2; exit 1; }
        driver="\"$fake\" $PROMPT_INPUT > \"$state/fake.log\" 2>&1 || true; sleep 1"
    fi
    cat > "$state/session" <<SESSION
#!/usr/bin/env bash
# Keeps stdin open like the daemon does, so live forms keep listening.
mkfifo "$state/in"
(cat "$state/request"; exec sleep 600) > "$state/in" &
feeder=\$!
"$app" --prompt < "$state/in" > "$out/$name.out" 2> "$state/app.log" &
prompt=\$!
sleep $settle
$([[ -n ${PROMPT_SHOT_AFTER:-} ]] && echo "$driver")
spectacle --background --nonotify --fullscreen --output "$out/$name-full.png" > "$state/spectacle.log" 2>&1 || true
$([[ -z ${PROMPT_SHOT_AFTER:-} ]] && echo "$driver")
sleep 0.5
kill \$prompt \$feeder 2>/dev/null || true
SESSION
    chmod 700 "$state/session"
    (
        cd "$state"
        export HOME="$state/home" XDG_CONFIG_HOME="$state/config" XDG_DATA_HOME="$state/data"
        export XDG_CACHE_HOME="$state/cache" XDG_RUNTIME_DIR="$state/r"
        export XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 XDG_SESSION_TYPE=wayland
        export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 KWIN_WAYLAND_NO_PERMISSION_CHECKS=1
        export QT_QPA_PLATFORM=wayland LANG=en_US.UTF-8
        unset DISPLAY WAYLAND_DISPLAY
        dbus-run-session -- kwin_wayland --virtual --no-lockscreen --no-global-shortcuts \
            --no-kactivities --width 1280 --height 900 --exit-with-session "$state/session" \
            > "$state/kwin.log" 2>&1 || true
    )
    if [[ ! -s $out/$name-full.png ]]; then
        echo "no $name screenshot; logs:" >&2
        tail -n 20 "$state/kwin.log" "$state/app.log" "$state/spectacle.log" >&2 || true
        cleanup "$state"
        exit 1
    fi
    # The virtual screen is black: crop to whatever is drawn on it.
    python3 - "$out/$name-full.png" "$out/$name.png" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
box = im.point(lambda v: 255 if v > 8 else 0).getbbox() or (0, 0, *im.size)
im.crop(box).save(sys.argv[2])
print(f"{sys.argv[2]}: {box}", file=sys.stderr)
PY
    if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi
}

status=0
for scene in "${scenes[@]}"; do
    request="$here/prompts/$scene.json"
    shoot "$scene-qt-$scheme" "$qt" "$request"
    shoot "$scene-gpui-$scheme" "$gpui" "$request"
    metrics="$(python3 "$compare" "$out/$scene-qt-$scheme.png" "$out/$scene-gpui-$scheme.png" "$out/$scene-$scheme")"
    echo "$scene $scheme: $metrics"
    if [[ -n ${PROMPT_INPUT:-} ]]; then
        if cmp -s "$out/$scene-qt-$scheme.out" "$out/$scene-gpui-$scheme.out"; then
            echo "$scene: same replies ($(wc -l < "$out/$scene-qt-$scheme.out") lines)"
        else
            echo "$scene: replies differ" >&2
            diff "$out/$scene-qt-$scheme.out" "$out/$scene-gpui-$scheme.out" >&2 || true
            status=1
        fi
    fi
    python3 - "$metrics" "${PARITY_MIN_SSIM:-0.9}" <<'PY' || status=1
import json, sys
m = json.loads(sys.argv[1])
if m["ssim"] < float(sys.argv[2]):
    sys.exit(f"SSIM {m['ssim']} is under {sys.argv[2]}: see the side-by-side image")
PY
done
exit $status
