# Activity trace preview

Run from the repository root with Qt 6 and the staged Lucide QML files used by
the regular QML tests.

```sh
blockwork-qt/trace-preview-tests/run.sh /path/to/blockstitch-debugger-inspector
```

The checkout needs the Blockstitch trace API from `b52b469`. The script supplies
a temporary Cargo override and the `blockwork_run_trace` compile flag. It runs
a saved and reopened macro through the real manual runner with an unavailable
input backend. Qt receives only the authored failure and caller IDs, with the
reopened macro for rendering. The fixture clicks the Activity links and checks
that each authored block is visible on the canvas.

The fixture directory is removed at exit. The preview uses a direct QML
property in the offscreen test and needs no daemon, wire change or app setting.
