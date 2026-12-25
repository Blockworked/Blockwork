#!/usr/bin/env bash
# Tests blockwork-core and blockwork-ffi on CI's Windows and macOS runners.
# Real-time tests run alone with three tries, since those machines stall. A real slowdown fails all three.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo test --no-fail-fast -p blockwork-core -p blockwork-ffi -- \
    --skip detect::bounded::tests:: --skip runner::tests::vision:: \
    --skip session:: --skip timed_pulses_observe_then_apply_and_release_each_control

timed() {
    for try in 1 2 3; do
        cargo test -p blockwork-core "$@" && return
        echo "Timing tests failed on try $try of 3" >&2
    done
    return 1
}
lib=(--lib -- --test-threads=1 detect::bounded::tests:: runner::tests::vision::)
if [ "$(uname)" = Darwin ]; then
    # A 30 ms sleep takes up to 190 ms on GitHub's macOS runners, so speed can't be measured there.
    # macOS has no virtual gamepad either, so the controller tests are left to Linux and Windows.
    timed "${lib[@]}" --skip overlapping_stages_look_thirty_times_a_second \
        --skip a_slow_detector_always_gets_the_newest_picture \
        --skip a_macro_can_ask_to_look_faster_than_ten_times_a_second
else
    timed "${lib[@]}"
    timed --test controller_pulses -- --test-threads=1
fi
