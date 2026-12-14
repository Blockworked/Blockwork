#!/usr/bin/env bash
# Daemon prompt check: runs parity/fixtures/prompt-macro.json (a form, then a
# message with what the form set; no input-sending blocks) in a headless
# KWin, once with the Qt prompt and once with the GPUI prompt picked through
# BLOCKWORK_PROMPT_EXE. KWin fake input fills the form inside that session
# only. A wrapper logs every line between the daemon and the prompt.
# Requests and replies must match across both runs. Usage:
#   blockwork-gpui/parity/prompts_daemon.sh <out-dir> [dark|light]
# Needs the daemon (PARITY_DAEMON, default ../target/debug/blockwork-daemon),
# the Qt app (PARITY_QT), this crate and parity/fake-input built.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
scheme="${2:-dark}"
qt="${PARITY_QT:-$root/target/debug/blockwork}"
gpui="${PARITY_GPUI:-$root/target/debug/blockwork-gpui}"
daemon="${PARITY_DAEMON:-$root/target/debug/blockwork-daemon}"
fake="${PARITY_FAKE:-$here/fake-input/target/debug/fake-input}"
fixture="$here/fixtures/prompt-macro.json"
qt="$(realpath "$qt")" daemon="$(realpath "$daemon")"
for bin in "$qt" "$gpui" "$daemon" "$fake"; do
    [[ -x $bin ]] || { echo "missing $bin: build it first" >&2; exit 1; }
done
# Screen pixels on the 1280 x 900 screen, where KWin centres the form:
# the name field's end, the check box, the format list, the slider, Save,
# then Enter for the message that follows.
steps=(click 640 362 wait 300 text " Lee" wait 300 click 455 403 wait 300
    click 640 466 wait 500 key 108 wait 200 key 28 wait 400 click 719 535 wait 300
    click 814 586 wait 1500 key 28 wait 800)
printf -v input ' %q' "${steps[@]}"

cleanup() {
    for _ in 1 2 3 4 5; do
        fusermount -u "$1/r/doc" 2>/dev/null || true
        rm -rf "$1" 2>/dev/null && return
        sleep 1
    done
}

# run <name> <prompt program>
run() {
    local name="$1" program="$2" state
    state="$(mktemp -d /tmp/bwd.XXXXXX)"
    mkdir -p "$state/config/Blockwork/macros" "$state/data" "$state/cache" "$state/home" "$state/log"
    mkdir -m 700 "$state/r"
    cp "$fixture" "$state/config/Blockwork/macros/prompt-parity.json"
    printf '{"onboarding_done":true,"selected_macro_id":"prompt-parity","color_scheme":"%s","animation_speed":0,"language":"en"}\n' \
        "$scheme" > "$state/config/Blockwork/settings.json"
    # Logs what the daemon writes to the prompt and reads back, per dialog.
    cat > "$state/prompt" <<WRAP
#!/usr/bin/env bash
n=\$(ls "$state/log" | wc -l)
tee "$state/log/\$n.in" | "$program" "\$@" 2> "$state/prompt-\$n.err" | tee "$state/log/\$n.out"
status=\${PIPESTATUS[1]}
echo "\$status" > "$state/prompt-\$n.status"
exit "\$status"
WRAP
    chmod 700 "$state/prompt"
    cat > "$state/session" <<SESSION
#!/usr/bin/env bash
BLOCKWORK_PROMPT_EXE="$state/prompt" "$daemon" --background > "$state/daemon.log" 2>&1 &
daemon=\$!
python3 "$here/drive.py" run_macro > "$state/drive.log" 2>&1
sleep 6
spectacle --background --nonotify --fullscreen --output "$out/$name-form.png" > /dev/null 2>&1 || true
"$fake" $input > "$state/fake.log" 2>&1 || true
sleep 1
kill \$daemon 2>/dev/null || true
wait \$daemon 2>/dev/null || true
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
            --no-kactivities --width 1280 --height 900 --exit-with-session "$state/session" \
            > "$state/kwin.log" 2>&1 || true
    )
    : > "$out/$name.log"
    for f in $(ls "$state/log" | sort -n); do
        echo "== $f" >> "$out/$name.log"
        # The daemon adds the language and animation speed; drop the PID-free rest as is.
        cat "$state/log/$f" >> "$out/$name.log"
    done
    if [[ $(cat "$state"/prompt-*.status 2>/dev/null) != $'0\n0' ]]; then
        cp "$state"/prompt-*.err "$out/" 2>/dev/null || true
        echo "$name did not exit cleanly from both prompts: see $out/$name.log" >&2
        cleanup "$state"
        return 1
    fi
    if [[ -n ${PARITY_KEEP:-} ]]; then echo "kept $state" >&2; else cleanup "$state"; fi
}

run qt "$qt"
run gpui "$gpui"
for name in qt gpui; do
    if ! grep -q '"message":"Ann Lee|true|HTML|72"' "$out/$name.log"; then
        echo "$name did not reach the summary message: see $out/$name.log" >&2
        exit 1
    fi
done
# The daemon can coalesce updates between polls. Compare the full requests
# and replies while retaining the raw acknowledgement streams in the logs.
diff -u <(sed '/^{"ack":/d' "$out/qt.log") <(sed '/^{"ack":/d' "$out/gpui.log")
echo "Both frontends returned the same replies and exited cleanly."
