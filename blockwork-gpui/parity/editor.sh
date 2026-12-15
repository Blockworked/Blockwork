#!/usr/bin/env bash
# Editor page parity: opens the same macro (PARITY_MACRO, default the
# editor baseline) in the Qt app and in the GPUI
# shell, each in its own headless KWin, screenshots the window and compares
# the two with blockstitch's compare.py. Usage:
#   blockwork-gpui/parity/editor.sh <out-dir> [dark|light]
# Build first: `cargo build -p blockwork-daemon -p blockwork-qt -p
# blockwork-gpui` in the Blockwork root. Needs kwin_wayland,
# spectacle, dbus-run-session and Python 3 with numpy and Pillow.
# PARITY_MIN_SSIM (default 0.9) fails the run below that score.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
scheme="${2:-dark}"
settle="${PARITY_SETTLE:-6}"
compare="$root/../blockstitch/tests/parity/compare.py"
hover="${PARITY_HOVER:-0}"
fake="${PARITY_FAKE_INPUT:-$here/fake-input/target/debug/fake-input}"
if [[ $hover == 1 && ! -x $fake ]]; then
    echo "Build the fake-input driver in $here/fake-input first" >&2
    exit 1
fi
# The editor baseline macro: loops, branches, a try block and variables.
fixture="${PARITY_MACRO:-$root/blockwork-model/tests/fixtures/editor-baseline/macro.json}"
fixture_id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$fixture")"
bin_dir="${PARITY_BIN_DIR:-$root/target/debug}"
qt="$bin_dir/blockwork"
gpui="$bin_dir/blockwork-gpui"
daemon="$bin_dir/blockwork-daemon"
for bin in "$qt" "$gpui" "$daemon"; do
    [[ -x $bin ]] || { echo "missing $bin: build it first" >&2; exit 1; }
done
[[ -f $compare ]] || { echo "missing $compare: check out blockstitch next to Blockwork" >&2; exit 1; }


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
bash "$here/private-input.sh" "$app" > "$state/app.log" 2>&1 &
app=\$!
sleep $settle
spectacle --background --nonotify --activewindow --output "$out/$name.png" > "$state/spectacle.log" 2>&1 || true
if [[ "$hover" == 1 ]]; then
    # Same rail and window size in both hosts. Capture the two hats separately.
    for step in rest:757:461 run:333:296 tray:338:358 leave:757:461; do
        IFS=: read -r pose x y <<< "\$step"
        "$fake" move "\$x" "\$y" wait 350 || break
        spectacle --background --nonotify --fullscreen --output "$state/\$pose.png" >> "$state/spectacle.log" 2>&1 || break
    done
    if [[ "$name" == gpui-* ]]; then
        # Narrow the palette, then confirm the same block is readable on hover.
        "$fake" move 517 411 down wait 150 move 397 411 wait 220 up move 750 460 wait 500
        spectacle --background --nonotify --fullscreen --output "$state/narrow.png"
        "$fake" move 338 358 wait 450
        spectacle --background --nonotify --fullscreen --output "$state/reveal.png"
        "$fake" move 750 460 wait 350
        spectacle --background --nonotify --fullscreen --output "$state/away.png"
    fi
fi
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
        if [[ $hover == 1 ]]; then export KWIN_WAYLAND_NO_PERMISSION_CHECKS=1; fi
        unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS BLOCKWORK_GPUI_OPEN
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
    if [[ $hover == 1 ]]; then
        mkdir -p "$out/$name-hover"
        local poses=(rest run tray leave)
        if [[ $name == gpui-* ]]; then poses+=(narrow reveal away); fi
        for pose in "${poses[@]}"; do
            if [[ ! -s $state/$pose.png ]]; then
                echo "Missing $name hover capture $pose" >&2
                cleanup "$state"
                exit 1
            fi
            mv "$state/$pose.png" "$out/$name-hover/$pose.png"
        done
    fi
    if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi
}

shoot "qt-$scheme" "$qt"
shoot "gpui-$scheme" "$gpui"
if [[ $hover == 1 ]]; then
    python3 "$here/check_hover.py" "$out/qt-$scheme-hover" "$out/gpui-$scheme-hover"
fi
metrics="$(python3 "$compare" "$out/qt-$scheme.png" "$out/gpui-$scheme.png" "$out/editor-$scheme")"
echo "$metrics"
python3 - "$metrics" "${PARITY_MIN_SSIM:-0.9}" <<'PY'
import json, sys
m = json.loads(sys.argv[1])
if m["ssim"] < float(sys.argv[2]):
    sys.exit(f"SSIM {m['ssim']} is under {sys.argv[2]}: see the side-by-side image")
PY
