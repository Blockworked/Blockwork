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

The shell opens existing macros, shows their canvas and activity, runs them
and drives the debugger bar, and sends common canvas edits, undo, redo and
save through the daemon. On Linux it draws its own frame like the Qt app:
shadow, rounded outline, resize grips, a draggable title bar and window
buttons. The settings page has every tab of the Qt one except the dialogs
(language completeness, input diagnostics, KWin plugin install, secret entry).

For a smoke run that leaves your macros and settings alone, point `HOME` and
the `XDG_*` directories at an empty folder. Keep `XDG_RUNTIME_DIR` short (a
relative `r` works) since the daemon socket path has a length limit, and set
`WAYLAND_DISPLAY` to the full path of your compositor socket.
