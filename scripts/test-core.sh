#!/usr/bin/env bash
# Tests blockwork-core and blockwork-ffi on CI's Windows and macOS runners.
# Real-time tests run alone with three tries, since those machines stall. A real slowdown fails all three.
# Extra arguments go to the test binaries, such as `--skip name`.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo test --no-fail-fast -p blockwork-core -p blockwork-ffi -- "$@" \
    --skip detect::bounded::tests:: --skip runner::tests::vision:: \
    --skip session:: --skip timed_pulses_observe_then_apply_and_release_each_control

timed() {
    for try in 1 2 3; do
        cargo test -p blockwork-core "$@" && return
        echo "Timing tests failed on try $try of 3" >&2
    done
    return 1
}
timed --lib -- "$@" --test-threads=1 detect::bounded::tests:: runner::tests::vision::
timed --test controller_pulses -- "$@" --test-threads=1
