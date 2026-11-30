# Desktop export workflow benchmark

Run from the Blockwork checkout on Linux with Plasma 6 KWin, kdotool, GTK 3
development headers, the AT-SPI 2 registry, D-Bus tools, a C compiler and Cargo.

```sh
scripts/desktop-export-benchmark/run.sh 10
```

The argument sets repetitions per case and defaults to three. The script
starts a virtual KWin output, a private session bus, and a separate
accessibility bus. Each case starts a GTK target in that session and uses a
fresh input and output directory. The benchmark runs the regular macro
runner in-process with the keyboard and mouse backend unavailable. It
uses the Native UI, Window and File blocks.

The script prints the artifact directory under `/tmp`. Each case keeps its
saved `workflow.json`, source and any export, target event log, and JSON
report. The driver uses Blockwork's normal file format to save and load the
macro. `runs/summary.json` reports case counts and nearest-rank p50, p95 and
maximum values in milliseconds for passing cases.

| Case | Acceptance |
| --- | --- |
| Nominal | Open the native GTK export dialog, confirm its foreground title, invoke Commit once, then wait for and compare the file. The driver independently compares its bytes with the generated source. |
| Wrong window | The intended dialog is visible in the background while a second window from the same process takes focus. Both offer Commit export. The macro reports the foreground mismatch. Neither window accepts Commit. |
| Blocking dialog | The modal notice takes focus and its Acknowledge button becomes available. The macro acknowledges once, waits for the export dialog, checks focus again, and verifies the export. |
| Expired blocker | The response becomes available after the bounded wait expires. The fixture stays up to observe the late cue. The macro issues no acknowledgement or export request. |
| Cancel after acceptance | After GTK accepts Commit and the macro enters its output wait, the driver sets the existing stop flag. The runner exits before the scheduled file publication. The driver observes that the already accepted effect completes once. |

## Timing and evidence

The compositor reports its own focus timestamps, window IDs, titles, app
classes and PIDs. The source ID is also resolved through Blockwork at
startup. The GTK target separately records focus, invocation acceptance,
dialog display and atomic file publication. A check at each accepted
action catches invocation without GTK focus.

GTK events, cancellation, runner exit and file-probe times use Linux's
monotonic clock. KWin and macro log markers use millisecond wall time. The
report stores the start and end clock anchors and the estimated conversion
uncertainty. Request markers come from Log blocks immediately before Invoke
and include any subsequent runner and accessibility dispatch overhead.
File arrival is bracketed by the last absent and first present filesystem
probes, with a nominal five-millisecond poll interval. The published
artifact is read back independently after the run.

The dialog and output waits use two seconds. The blocker wait uses 1.5
seconds, with the late control becoming available about 2.7 seconds after
the dialog opens. Request headroom estimates use the blocker observation
marker before the wait. Process cleanup is measured from the fixture's
termination request to observed exit, following the deliberate observation
period after the macro finishes.

## Follow-up coverage

The macro checks a foreground title and then resolves an accessibility
selector in a separate operation. Blockwork exposes the exact identity
through its window API, while Native UI actions accept descriptive
selectors. A shared binding that can be validated at the action boundary
would cover a same-title replacement or focus change between the check and
the action. The fixture observes IDs independently and exercises the
same-app different-title case.

The blocking case uses an authored branch and a timed wait. Runner
cancellation interrupts that wait, and an accepted GTK request can still
write its file. Cancellation while a native accessibility call is in
flight, nested priority, restart and output reconciliation need separate
cases. The baseline uses a custom GTK export dialog for one application.
A file chooser, another application, visual-capture settings under load,
and provider queue age or dropped observations require additional fixture
coverage.
