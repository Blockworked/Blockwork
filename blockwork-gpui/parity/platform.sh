#!/usr/bin/env bash
# G9 platform checks: runs the GPUI shell (or the Qt app) in a headless
# `kwin_wayland --virtual` with a chosen output scale, output count and
# keyboard layout, captures the whole desktop before and after optional
# fake-input steps, and can dump the AT-SPI tree. Usage:
#   blockwork-gpui/parity/platform.sh <out-dir> <name>
# Settings, all optional:
#   PLATFORM_APP      gpui (default), qt, or a program path
#   PLATFORM_SCALE    output scale, e.g. 1.25, or one per output: 1,1.5 (default 1)
#   PLATFORM_OUTPUTS  number of outputs, side by side (default 1)
#   PLATFORM_SIZE     each output's mode in device pixels (default 1600x1100)
#   PLATFORM_LAYOUT   xkb layout, e.g. de or fr (default us)
#   PLATFORM_OPEN     BLOCKWORK_GPUI_OPEN for the shell
#   PLATFORM_PROMPT   open a prompt JSON file instead of the editor
#   PLATFORM_STEPS    fake-input steps (screen pixels) before the second shot
#   PLATFORM_A11Y=1   write <name>-a11y.txt with the app's accessibility tree
#   PLATFORM_A11Y_PRESS  control names to activate through AT-SPI (quoted)
#   PLATFORM_SETTLE   seconds before the first shot (default 6)
#   PLATFORM_MACRO    the macro to open (default the editor baseline)
#   PARITY_FAKE       fake-input executable (default parity/fake-input build)
# Output: <name>-before.png, <name>-after.png (with steps), <name>-app.log,
# <name>-kwin.log. Fake input only reaches this headless session.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
name="$2"
scale="${PLATFORM_SCALE:-1}"
outputs="${PLATFORM_OUTPUTS:-1}"
size="${PLATFORM_SIZE:-1600x1100}"
layout="${PLATFORM_LAYOUT:-us}"
settle="${PLATFORM_SETTLE:-6}"
fixture="${PLATFORM_MACRO:-$root/blockwork-model/tests/fixtures/editor-baseline/macro.json}"
fixture_id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$fixture")"
case "${PLATFORM_APP:-gpui}" in
    gpui) app="$root/target/debug/blockwork-gpui" ;;
    qt) app="$root/target/debug/blockwork" ;;
    *) app="$PLATFORM_APP" ;;
esac
daemon="$(dirname "$app")/blockwork-daemon"
launch="\"$app\" > \"$out/$name-app.log\" 2>&1"
if [[ -n ${PLATFORM_PROMPT:-} ]]; then
    python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1]))))' "$PLATFORM_PROMPT" > "$out/$name-request.json"
    launch="\"$app\" --prompt < \"$out/$name-request.json\" > \"$out/$name-replies.jsonl\" 2> \"$out/$name-app.log\""
fi
fake="${PARITY_FAKE:-$here/fake-input/target/debug/fake-input}"
[[ -x $app ]] || { echo "missing $app: build it first" >&2; exit 1; }
[[ -n ${PLATFORM_PROMPT:-} || -x $daemon ]] || { echo "missing $daemon: copy the debug daemon next to the app" >&2; exit 1; }
if [[ -n ${PLATFORM_STEPS:-} && ! -x $fake ]]; then
    echo "missing $fake: cargo build in parity/fake-input" >&2
    exit 1
fi

state="$(mktemp -d /tmp/bwg.XXXXXX)"
cleanup() {
    for _ in 1 2 3 4 5; do
        fusermount -u "$state/r/doc" 2>/dev/null || true
        fusermount -u "$state/r/gvfs" 2>/dev/null || true
        rm -rf "$state" 2>/dev/null && return
        sleep 1
    done
}
trap cleanup EXIT
mkdir -p "$state/config/Blockwork/macros" "$state/data" "$state/cache" "$state/home"
mkdir -m 700 "$state/r"
cp "$fixture" "$state/config/Blockwork/macros/parity.json"
printf '{"onboarding_done":true,"selected_macro_id":"%s","color_scheme":"dark","animation_speed":0,"palette_layout":"rail","language":"en"}\n' \
    "$fixture_id" > "$state/config/Blockwork/settings.json"
printf '[Layout]\nLayoutList=%s\nUse=true\n' "$layout" > "$state/config/kxkbrc"

a11y=""
if [[ -n ${PLATFORM_A11Y:-} ]]; then
    a11y="python3 '$here/a11y_dump.py' '$(basename "$app")' ${PLATFORM_A11Y_PRESS:-} > '$out/$name-a11y.txt' 2>&1 || touch '$state/a11y-failed'"
fi
steps=""
if [[ -n ${PLATFORM_STEPS:-} ]]; then
    steps="'$fake' $PLATFORM_STEPS > '$state/fake.log' 2>&1 || cat '$state/fake.log' >&2
sleep 1
spectacle --background --nonotify --fullscreen --output '$out/$name-after.png' > /dev/null 2>&1 || true"
fi
cat > "$state/session" <<SESSION
#!/usr/bin/env bash
set -e
# kwin's --scale only enlarges the virtual mode; set the real output scale here.
scales=(${scale//,/ })
for i in \$(seq 0 $((outputs - 1))); do
    s=\${scales[\$i]:-\${scales[-1]}}
    kscreen-doctor "output.Virtual-\$i.scale.\$s"
done
kscreen-doctor -o > "$out/$name-outputs.txt"
sleep 1
$([[ -n $a11y ]] && printf '%s\n' \
    "# No systemd here to activate them: start the a11y bus and registry by hand." \
    "/usr/lib/at-spi-bus-launcher --launch-immediately > /dev/null 2>&1 &" \
    "sleep 1; /usr/lib/at-spi2-registryd > /dev/null 2>&1 &" \
    "sleep 1; busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true || true")
BLOCKWORK_GPUI_OPEN='${PLATFORM_OPEN:-}' $launch &
app=\$!
sleep $settle
spectacle --background --nonotify --fullscreen --output "$out/$name-before.png" > /dev/null 2>&1 || true
$a11y
$steps
kill \$app 2>/dev/null || true
wait \$app 2>/dev/null || true
[[ -n '${PLATFORM_PROMPT:+yes}' ]] || "$here/stop_own.sh" "$state/r" "$daemon"
SESSION
chmod 700 "$state/session"
(
    cd "$state"
    export HOME="$state/home" XDG_CONFIG_HOME="$state/config" XDG_DATA_HOME="$state/data"
    export XDG_CACHE_HOME="$state/cache" XDG_RUNTIME_DIR="$state/r" XDG_STATE_HOME="$state/data"
    export XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 XDG_SESSION_TYPE=wayland
    export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 KWIN_WAYLAND_NO_PERMISSION_CHECKS=1
    export QT_QPA_PLATFORM=wayland LANG=en_US.UTF-8
        unset DISPLAY WAYLAND_DISPLAY AT_SPI_BUS_ADDRESS FLATPAK_ID BLOCKWORK_PROMPT_SCRIPT
    bash "$here/private-input.sh" dbus-run-session -- kwin_wayland --virtual --no-lockscreen --no-global-shortcuts \
        --no-kactivities --socket "bwg-$name-$$" --width "${size%x*}" --height "${size#*x}" \
        --output-count "$outputs" --exit-with-session "$state/session" \
        > "$out/$name-kwin.log" 2>&1 || true
)
[[ -s $out/$name-before.png ]] || { echo "no screenshot for $name; see $out/$name-kwin.log" >&2; exit 1; }
[[ ! -e $state/a11y-failed ]] || { echo "AT-SPI check failed; see $out/$name-a11y.txt" >&2; exit 1; }
echo "$out/$name-before.png"
