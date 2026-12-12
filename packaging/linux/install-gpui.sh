#!/usr/bin/env bash
# Installs the experimental GPUI frontend beside an installed Blockwork, never
# in place of the Qt app: it uses the same daemon from the same folder.
# usage: packaging/linux/install-gpui.sh DESTDIR [PREFIX=/usr, may be ""] [GPUI_BIN]
# GPUI_BIN defaults to blockwork-gpui/target/release/blockwork-gpui. Set
# WITH_DAEMON to a daemon binary to install it too (a standalone preview).
set -euo pipefail
cd "$(dirname "$0")/../.."
dest="${1:?DESTDIR}"
prefix="${2-/usr}"
gpui="${3:-blockwork-gpui/target/release/blockwork-gpui}"
root="$dest$prefix"

[[ -x $gpui ]] || { echo "missing $gpui: build blockwork-gpui in release first" >&2; exit 1; }
# Starts the daemon from beside its own (resolved) path, like the Qt app.
install -Dm755 "$gpui" "$root/lib/blockwork/blockwork-gpui"
if [[ -n ${WITH_DAEMON:-} ]]; then
    install -Dm755 "$WITH_DAEMON" "$root/lib/blockwork/blockwork-daemon"
fi
install -d "$root/bin"
# Relative, so a staged tree works wherever it is unpacked.
ln -sf ../lib/blockwork/blockwork-gpui "$root/bin/blockwork-gpui"
install -Dm644 res/blockwork-gpui.desktop "$root/share/applications/com.blockworked.Blockwork.GPUI.desktop"
install -Dm644 res/icons/blockwork.png "$root/share/icons/hicolor/512x512/apps/blockwork.png"
