#!/usr/bin/env bash
set -euo pipefail

test_dir=$(cd "$(dirname "$0")" && pwd)
blockstitch=$(realpath "${1:?Pass the local Blockstitch debugger checkout}")
cd "$test_dir/../.."
temporary=$(mktemp -d)
trap 'rm -rf "$temporary"' EXIT
mkdir "$temporary/tests"
mkdir -m 700 "$temporary/runtime"
export XDG_CONFIG_HOME="$temporary/config" XDG_DATA_HOME="$temporary/data"
export XDG_CACHE_HOME="$temporary/cache" XDG_RUNTIME_DIR="$temporary/runtime"
cp "$test_dir"/tst_*.qml "$temporary/tests/"
python3 - "$blockstitch" > "$temporary/cargo-config.toml" <<'PY'
import json
import sys

root = sys.argv[1]
print("paths =", json.dumps([root, root + "/crates/blockstitch-core", root + "/crates/blockstitch-ffi"]))
PY
RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--cfg blockwork_run_trace" \
    cargo --config "$temporary/cargo-config.toml" run --locked --offline --quiet \
    -p blockwork-core --no-default-features --example activity-trace-preview \
    -- "$temporary/macro.json" > "$temporary/tests/fixture.json"
BLOCKWORK_ANY_BLOCKSTITCH=1 BLOCKWORK_QML_TESTS="$temporary/tests" QML_XHR_ALLOW_FILE_READ=1 \
    python3 blockwork-qt/tests/run.py "$blockstitch"
