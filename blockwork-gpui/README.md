# Blockwork GPUI

Experimental desktop frontend for G6. The separate Cargo workspace keeps the
GPUI dependencies out of Blockwork's regular build and release jobs.

Build the daemon from the Blockwork root, then build the frontend from this
directory. Run the two executables from the same directory so the shared
client can start the daemon if needed. Use the same debug or release profile
for both executables.

```sh
cargo build --locked -p blockwork-daemon
cd blockwork-gpui
cargo build --locked
cp ../target/debug/blockwork-daemon target/debug/
target/debug/blockwork-gpui
```

The frontend uses the sibling `blockstitch` checkout while G4 is in progress.
Both crates pin standalone GPUI v0.3.0 at `531fd5d` and use Rust 1.100.0.

The shell opens macros from the library popup, edits them on the canvas with
the palette laid over it, runs and records them, shows run marks,
breakpoints, the debugger bar and the activity panel, and sends edits, undo,
redo and save through the daemon. The header has the macro menu, Record with
its settings, and narrower layouts as the window shrinks. Dialogs cover new
macro, templates, delete, move to folder, macro settings, recording settings,
import review, bundles, Community macros, language, input diagnostics and the
KWin plugin, and Settings' secret entry. Block menus follow Qt per target
(Run strand on a strand's top block, the recording target), fields have
Qt's text menu, and run trace rows, linked errors and the debugger bar
reveal their block. On Linux it draws its own frame like the Qt app: shadow,
rounded outline, resize grips, a draggable title bar and window buttons.

For captures, `BLOCKWORK_GPUI_OPEN` opens something once the macro shows:
`library`, `community`, `trace`, `import:<path>`, `macro_settings:<tab>` or a
macro menu action such as `bundle`. `BLOCKWORK_GPUI_TRACE` names a completed
run trace (`{documentId, failures}`) for the activity panel's Run trace tab.

For a smoke run that leaves your macros and settings alone, point `HOME` and
the `XDG_*` directories at an empty folder. Keep `XDG_RUNTIME_DIR` short (a
relative `r` works) since the daemon socket path has a length limit, and set
`WAYLAND_DISPLAY` to the full path of your compositor socket.

## Editor parity

`parity/editor.sh <out-dir> [dark|light]` opens the same macro in the Qt app
and in this shell, each in its own headless `kwin_wayland --virtual`,
captures both with Spectacle and compares them with blockstitch's
`tests/parity/compare.py`. It needs both apps and the daemon built in debug,
and fails below `PARITY_MIN_SSIM` (0.9 by default). `PARITY_MACRO` picks
another fixture, `PARITY_SETTLE` the seconds to wait before capture, and
`PARITY_KEEP=1` keeps the temporary state folder.
