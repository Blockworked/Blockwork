#!/usr/bin/env bash
set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
binary="${CARGO_TARGET_DIR:-$root/target}/${BLOCKWORK_VISUAL_PROFILE:-debug}/examples/reactive_route_fixture"
if [[ ! -x $binary ]]; then
    echo "Build the fixture with cargo build --locked --profile ${BLOCKWORK_VISUAL_PROFILE:-dev} -p blockwork-core --example reactive_route_fixture" >&2
    exit 1
fi
if [[ $# == 0 ]]; then
    echo "Specify capture milliseconds, observer count, optional cadence and optional scenario" >&2
    exit 2
fi
if [[ $1 == --external || $1 == --external-macro || $1 == --authored-controller || $1 == --authored-steering || $1 == --authored-cue || $1 == --visual-relay || $1 == --sustained-relay || $1 == --sustained-relay-soak ]]; then
    mode=()
else
    mode=(--continuous-benchmark)
fi
run=$(mktemp -d /tmp/blockwork-visual.XXXXXX)
trap 'rm -rf -- "$run"' EXIT
mkdir -m 700 "$run/runtime" "$run/config"
export XDG_RUNTIME_DIR="$run/runtime" XDG_CONFIG_HOME="$run/config"
export XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 XDG_SESSION_TYPE=wayland
export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 BLOCKWORK_ISOLATED_VISUAL_BENCHMARK=1
unset DISPLAY WAYLAND_DISPLAY
if [[ $1 == --external ]]; then
    mkdir "$XDG_CONFIG_HOME/Blockwork"
    printf '{"virtual_gamepad_enabled":true}\n' > "$XDG_CONFIG_HOME/Blockwork/settings.json"
fi
{
    printf '#!/usr/bin/env bash\nstatus=0\n'
    printf '%q ' "$binary" "${mode[@]}" "$@"
    printf '> %q || status=$?\nprintf "%%s\\n" "$status" > %q\n' "$run/report.json" "$run/status"
} >"$run/session"
chmod 700 "$run/session"

if ! dbus-run-session -- kwin_wayland --virtual --xwayland --no-lockscreen \
    --no-global-shortcuts --no-kactivities --exit-with-session "$run/session" >"$run/kwin.log" 2>&1 ||
    [[ ! -f $run/status ]]
then
    cat "$run/kwin.log" >&2
    exit 1
fi
cat "$run/report.json"
status=$(<"$run/status")
if [[ $status != 0 ]]; then
    tail -n 30 "$run/kwin.log" >&2
fi
exit "$status"
