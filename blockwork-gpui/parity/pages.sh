#!/usr/bin/env bash
# G7 page parity: opens one page in the Qt app (driven with KWin's fake input)
# and in the GPUI shell (through BLOCKWORK_GPUI_OPEN), each in its own headless
# KWin, against a local stand-in for the Community site, and compares the two
# captures with blockstitch's compare.py. Usage:
#   blockwork-gpui/parity/pages.sh <page> <out-dir> [dark|light]
# Pages: block_library, block_library_pack, block_library_lifecycle, community, community_preview,
# community_review, community_import, window_designer, window_designer_apply,
# inspector.
# Build as for editor.sh, plus `cargo build` in parity/fake-input.
# PARITY_MIN_SSIM (default 0.9) fails the run below that score.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
name="$1"
out="$(mkdir -p "$2" && cd "$2" && pwd)"
scheme="${3:-dark}"
settle="${PARITY_SETTLE:-6}"
compare="${PARITY_COMPARE:-$root/../blockstitch/tests/parity/compare.py}"
fixture="$root/blockwork-model/tests/fixtures/editor-baseline/macro.json"
open="$name"
gpui_steps=()
stage=""
confirm=()
# Clicks in screen pixels: the 1600 x 1100 screen centres the Qt window.
case "$name" in
    block_library|block_library_pack|block_library_lifecycle)
        open=block_library
        steps=(click 207 655 wait 400 click 412 234 wait 1500)
        if [[ $name != block_library ]]; then
            gpui_steps=(click 375 362 wait 1000)
            steps+=("${gpui_steps[@]}")
        fi ;;
    community|community_preview|community_review|community_import)
        open=community
        steps=(click 375 133 wait 800 click 507 687 wait 1500)
        if [[ $name != community ]]; then
            gpui_steps=(click 540 398 wait 1000)
            if [[ $name == community_review || $name == community_import ]]; then
                gpui_steps+=(click 1053 829 wait 1000)
            fi
            if [[ $name == community_import ]]; then
                gpui_steps+=(click 915 588 wait 1000)
            fi
            steps+=("${gpui_steps[@]}")
        fi ;;
    window_designer|window_designer_apply)
        open=window_designer
        fixture="$here/fixtures/window-designer.json"
        steps=(click 1093 675 wait 1000)
        if [[ $name == window_designer_apply ]]; then
            gpui_steps=(click 1120 312 wait 300 press 29 key 30 release 29 text "Daily report" wait 300 click 1290 869)
            steps+=("${gpui_steps[@]}")
        fi ;;
    inspector)
        # Pin a point in the editor, then move onto the desktop before capture.
        gpui_steps=(click 662 564 wait 900 move 1000 400 wait 400 click 1000 400 wait 1000)
        steps=(click 521 133 wait 800 click 571 481 wait 800 "${gpui_steps[@]}") ;;
    *) echo "unknown page $name" >&2; exit 2 ;;
esac
fixture_id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$fixture")"
bin_dir="${PARITY_BIN_DIR:-$root/target/debug}"
qt="$bin_dir/blockwork"
gpui="$bin_dir/blockwork-gpui"
daemon="$bin_dir/blockwork-daemon"
fake="${PARITY_FAKE_INPUT:-$here/fake-input/target/debug/fake-input}"
for bin in "$qt" "$gpui" "$daemon" "$fake"; do
    [[ -x $bin ]] || { echo "missing $bin: build it first" >&2; exit 1; }
done
[[ -f $compare ]] || { echo "missing $compare: check out blockstitch next to Blockwork" >&2; exit 1; }

cleanup() {
    for _ in 1 2 3 4 5; do
        fusermount -u "$1/r/doc" 2>/dev/null || true
        fusermount -u "$1/r/gvfs" 2>/dev/null || true
        rm -rf "$1" 2>/dev/null && return
        sleep 1
    done
}

# shoot <capture> <app> [fake-input steps...]
shoot() {
    local capture="$1" app="$2" state mock
    shift 2
    state="$(mktemp -d /tmp/bwp.XXXXXX)"
    mkdir -p "$state/config/Blockwork/macros" "$state/data" "$state/cache" "$state/home"
    mkdir -m 700 "$state/r"
    local macro="$state/config/Blockwork/macros/$fixture_id.json"
    cp "$source_macro" "$macro"
    printf '{"onboarding_done":true,"selected_macro_id":"%s","color_scheme":"%s","animation_speed":0,"palette_layout":"rail","language":"en"}\n' \
        "$fixture_id" "$scheme" > "$state/config/Blockwork/settings.json"
    python3 -B "$here/mock_site.py" "$state/port" ${stage:+"$stage"} & mock=$!
    for _ in $(seq 50); do [[ -s $state/port ]] && break; sleep 0.1; done
    local driver=true
    if (( $# )); then
        printf -v driver '%q ' "$fake" "$@"
    fi
    local review=""
    if (( ${#confirm[@]} )); then
        printf -v review 'spectacle --background --nonotify --activewindow --output %q\n%q ' "$state/review.png" "$fake"
        review+="${confirm[*]} move 1590 1090"
    fi
    cat > "$state/session" <<SESSION
#!/usr/bin/env bash
set -e
"$app" > "$state/app.log" 2>&1 &
app=\$!
stop() {
    kill "\$app" 2>/dev/null || true
    wait "\$app" 2>/dev/null || true
    "$here/stop_own.sh" "$state/r" "$daemon"
}
trap stop EXIT
sleep $settle
$driver > "$state/fake.log" 2>&1
$review
sleep 1
spectacle --background --nonotify --activewindow --output "$state/capture.png" > "$state/spectacle.log" 2>&1
SESSION
    chmod 700 "$state/session"
    (
        cd "$state"
        export HOME="$state/home" XDG_CONFIG_HOME="$state/config" XDG_DATA_HOME="$state/data"
        export XDG_CACHE_HOME="$state/cache" XDG_RUNTIME_DIR="$state/r" XDG_STATE_HOME="$state/data/state"
        export XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 XDG_SESSION_TYPE=wayland
        export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 KWIN_WAYLAND_NO_PERMISSION_CHECKS=1
        export QT_QPA_PLATFORM=wayland LANG=en_US.UTF-8
        export BLOCKWORK_COMMUNITY_URL="http://127.0.0.1:$(cat "$state/port")" BLOCKWORK_GPUI_OPEN="$open"
        unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
        bash "$here/private-input.sh" dbus-run-session -- kwin_wayland --virtual --no-lockscreen --no-global-shortcuts \
            --no-kactivities --width 1600 --height 1100 --exit-with-session "$state/session" \
            > "$state/kwin.log" 2>&1 || true
    )
    kill "$mock" 2>/dev/null || true
    wait "$mock" 2>/dev/null || true
    if [[ ! -s $state/capture.png ]]; then
        echo "no $capture screenshot; logs:" >&2
        tail -n 20 "$state/kwin.log" "$state/app.log" "$state/fake.log" "$state/spectacle.log" >&2 || true
        cleanup "$state"
        exit 1
    fi
    mv "$state/capture.png" "$out/$capture.png"
    local saved=0
    if [[ $name == inspector ]]; then
        # A comparison alone can pass if both captures show only the Pick button.
        python3 - "$out/$capture.png" <<'PYTHON' || saved=$?
import sys
from PIL import Image

with Image.open(sys.argv[1]) as shot:
    if shot.height < 300 or shot.width > 600:
        sys.exit(f"Expected the pinned inspector, got a {shot.width} x {shot.height} window")
PYTHON
    elif [[ $name == block_library_lifecycle ]]; then
        if (( ${#confirm[@]} )); then
            mv "$state/review.png" "$out/$capture-review.png"
        fi
        cp "$macro" "$out/$capture.json"
        python3 "$here/pack_lifecycle.py" "$stage" "$out/$capture.json" "$source_macro" || saved=$?
    elif [[ $name == window_designer_apply ]]; then
        python3 - "$macro" <<'PY' || saved=$?
import json, sys
with open(sys.argv[1]) as source:
    macro = json.load(source)
title = macro["strands"][0]["instructions"][1]["kind"]["ShowWindow"]["title"]
if title != {"kind": "Text", "value": "Daily report"}:
    sys.exit(f"Expected the designed window title to save, found {title!r}")
print("Saved window title")
PY
    elif [[ $name == community_import ]]; then
        python3 - "$state/config/Blockwork/macros" <<'PY' || saved=$?
import json, sys
from pathlib import Path

macros = [json.loads(path.read_text()) for path in Path(sys.argv[1]).glob("*.json")]
imported = [macro for macro in macros if macro["name"] == "First run"]
if len(imported) != 1:
    sys.exit("Expected one imported copy of First run")
blocks = imported[0]["strands"][0]["instructions"]
if [block["kind"] if isinstance(block["kind"], str) else next(iter(block["kind"]))
        for block in blocks] != ["WhenRan", "Wait", "Log"]:
    sys.exit("Imported macro does not contain the previewed blocks")
print("Saved imported macro")
PY
    fi
    if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi
    return "$saved"
}

gpui_steps+=(move 1590 1090)
steps+=(move 1590 1090)

compare_pair() {
    local metrics
    metrics="$(python3 "$compare" "$out/$1-qt-$scheme.png" "$out/$1-gpui-$scheme.png" "$out/$1-$scheme")"
    echo "$metrics"
    python3 - "$metrics" "${PARITY_MIN_SSIM:-0.9}" <<'PY'
import json, sys
m = json.loads(sys.argv[1])
if m["ssim"] < float(sys.argv[2]):
    sys.exit(f"SSIM {m['ssim']} is under {sys.argv[2]}: see the side-by-side image")
PY
}

source_macro="$fixture"
if [[ $name == block_library_lifecycle ]]; then
    # Each fresh daemon loads only its own frontend's last saved macro.
    for stage in install update remove reopen; do
        case "$stage" in
            install) action=(click 1160 232 wait 900); confirm=(click 890 638) ;;
            update) action=(click 992 232 wait 900); confirm=(click 890 650) ;;
            remove) action=(click 1185 232 wait 900); confirm=(click 884 622) ;;
            reopen) action=(); confirm=() ;;
        esac
        for ui in qt gpui; do
            source_macro="$fixture"
            if [[ $stage != install ]]; then
                source_macro="$out/$name-$previous-$ui-$scheme.json"
            fi
            if [[ $ui == qt ]]; then
                drive=("${steps[@]}")
            else
                drive=("${gpui_steps[@]}")
            fi
            shoot "$name-$stage-$ui-$scheme" "${!ui}" "${drive[@]}" "${action[@]}" move 1590 1090
        done
        compare_pair "$name-$stage"
        previous="$stage"
    done
else
    shoot "$name-qt-$scheme" "$qt" "${steps[@]}"
    shoot "$name-gpui-$scheme" "$gpui" "${gpui_steps[@]}"
    compare_pair "$name"
fi
