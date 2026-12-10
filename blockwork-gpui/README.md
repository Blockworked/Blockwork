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

The shell opens existing macros, shows their canvas and activity, and uses the
daemon for run, stop, common canvas edits, and the appearance setting. The
palette offers the shared catalog's static prefabs that the renderer can load.
Full catalog rendering, the custom window frame, remaining settings, and
end-to-end editor parity are still G6 work.
