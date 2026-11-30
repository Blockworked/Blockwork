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
uses the Native UI, Window and File blocks, plus a scoped Linux runner
prototype for invoking the bound AT-SPI button in the guarded cases.

The script prints the artifact directory under `/tmp`. Each case keeps its
saved `workflow.json`, source and any export, target event log, and JSON
report. The driver uses Blockwork's normal file format to save and load the
macro. `runs/summary.json` reports case counts and nearest-rank p50, p95 and
maximum values in milliseconds for passing cases.

| Case | Acceptance |
| --- | --- |
| Nominal | Open the native GTK export dialog, confirm its foreground title, invoke Commit once, then wait for and compare the file. The driver independently compares its bytes with the generated source. |
| Wrong window | The intended dialog is visible in the background while a second window from the same process takes focus. Both offer Commit export. The macro reports the foreground mismatch. Neither window accepts Commit. |
| Replaced window | After the authored title check, destroy the intended dialog and present a new dialog with the same title, process and Commit button. Release the workflow only after KWin and GTK confirm the replacement. The baseline case reproduces one Commit on the replacement and an output timeout. |
| Exact reference probe | At the same boundary, send AT-SPI `DoAction(0)` to the original button's saved bus name and object path. Record the protocol reply and verify that neither dialog accepts Commit. The authored workflow ends at the barrier. |
| Blocking dialog | The modal notice takes focus and its Acknowledge button becomes available. The macro acknowledges once, waits for the export dialog, checks focus again, and verifies the export. |
| Expired blocker | The response becomes available after the bounded wait expires. The fixture stays up to observe the late cue. The macro issues no acknowledgement or export request. |
| Cancel after acceptance | After GTK accepts Commit and the macro enters its output wait, the driver sets the existing stop flag. The runner exits before the scheduled file publication. The driver observes that the already accepted effect completes once. |
| Guarded nominal | The saved macro binds the live AT-SPI dialog and button, invokes once and verifies the output. The driver independently checks one GTK Commit and the output bytes. |
| Guarded replacement | The saved macro binds before the same-title replacement and waits inside the block. The driver releases it after KWin and GTK report the replacement. The runner refuses the retired references before sending. Neither dialog accepts Commit. |
| Guarded absent | Remove the Commit button before showing the dialog. Report an absent selection and send no action. |
| Guarded expired | Bind the dialog and button, then wait inside the block past the binding deadline. Report expiry and send no action. |
| Guarded late | Receive `true` from AT-SPI. The driver observes GTK Commit after its 150 ms observation budget. The macro then verifies the output. |
| Guarded unobserved | Receive `true` from AT-SPI while the fixture ignores the request. The macro reports its output wait expired. The driver observes neither GTK acceptance nor a file through the recorded cutoff. |

## Timing and evidence

The compositor reports its own focus timestamps, window IDs, titles, app
classes and PIDs. The source ID is also resolved through Blockwork at
startup. The GTK target separately records focus, invocation acceptance,
dialog display and atomic file publication. A check at each accepted
action catches invocation without GTK focus.

GTK events, cancellation, runner exit and file-probe times use Linux's
monotonic clock. KWin and macro log markers use millisecond wall time. The
report stores the start and end clock anchors and the estimated conversion
uncertainty. Request markers come from Log blocks before Invoke and include runner
and accessibility preflight time. A guarded request marker records an
attempt. The separate dispatch record says whether AT-SPI was contacted.
File arrival is bracketed by the last absent and first present filesystem
probes, with a nominal five-millisecond poll interval. The published
artifact is read back independently after the run.

The dialog and output waits use two seconds. The blocker wait uses 1.5
seconds, with the late control becoming available about 2.7 seconds after
the dialog opens. Request headroom estimates use the blocker observation
marker before the wait. Process cleanup is measured from the fixture's
termination request to observed exit, following the deliberate observation
period after the macro finishes.

## Target identity at the action boundary

In the replacement cases the saved macro logs a successful title check, then
waits at a fixture barrier. The driver samples the original KWin UUID and
AT-SPI tree, requests replacement on the private session bus, and waits for
both the KWin focus event and GTK activation of the replacement. It records the
new active UUID and AT-SPI tree before releasing the runner. This sequence
makes the check-to-invoke change deterministic. The per-case `replacement`
report records the two compositor IDs, both AT-SPI snapshots, the stale
object states and, in the direct probe, the `DoAction` reply. GTK acceptance
and file publication are scored independently of that reply.

The ordinary Native UI block resolves its selector again at invocation.
Once the original dialog disappears, the replacement is the sole match.
The eventual output timeout comes after the replacement has already accepted
the request.

KWin's `internalId` identifies a compositor window. AT-SPI references identify
objects by D-Bus name and object path. AT-SPI's `AccessibleId` is
application-defined. The fixture's two GTK frames had distinct AT-SPI paths
but shared a bus owner, window attributes, empty `AccessibleId` and identical
reported screen extents. Both reported `Active` when sampled on their
respective turns. The fixture controls which dialog is present during each
sample. The interfaces inspected here expose no authoritative join from a
native GTK Wayland frame to its KWin UUID. Blockwork's picker uses PID, name
and title heuristics, which are insufficient for this binding. [KWin window
identity](https://github.com/KDE/kwin/blob/v6.8.3/src/window.h#L349-L363),
[AT-SPI Accessible interface](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Accessible.html),
[GTK 3 window accessibility](https://github.com/GNOME/gtk/blob/gtk-3-24/gtk/a11y/gtkwindowaccessible.c#L293-L340).

The retired GTK objects returned an empty state. The AT-SPI call to the
retired button replied `true` while GTK recorded no Commit. In the tested
2.62.2 ATK bridge, `DoAction` sends `true` before calling the toolkit and
discards the toolkit's return value. Record a protocol reply separately
from app acceptance and independently verified output. [ATK bridge
implementation](https://github.com/GNOME/at-spi2-core/blob/2.62.2/atk-adaptor/adaptors/action-adaptor.c#L183-L205).

### Measured results

On KWin 6.8.3, GTK 3.24.52 and AT-SPI 2.62.2, all 70 cases passed (ten
per scenario). The replacement accepted Commit in all ten baseline runs
and the exact-reference probe reached neither dialog in all ten probe runs.
Every probe received `true` from AT-SPI. Request-to-replacement acceptance
was 7.7 ms median and 34.0 ms p95 and maximum, with up to 1.002 ms clock
conversion uncertainty. After cancellation following GTK acceptance, the
runner exited in 12.5 ms median and 14.6 ms maximum. The accepted export
published once on each run after the runner exited.

### Adapter contract

- Start with an explicitly selected accessibility frame or a cooperating
  provider that supplies an authoritative surface-to-frame binding. Keep a
  run-scoped reference to the frame and element together with the bus session
  and provider generation. A strict KWin guard requires a provider that can
  supply and validate that binding. A selection made entirely through
  accessibility can only promise accessibility-side identity.
- Revalidate the exact references, ancestry, live and enabled state,
  and any required foreground condition immediately before dispatch. Invalidate
  on replacement, disconnect, uncertain ancestry or expiry, and require a
  fresh bind. Treat process, title, bounds and focus timing as diagnostics.
  Dispatch to the captured element reference without resolving the selector
  again. Separate KWin and AT-SPI reads leave a race before toolkit dispatch.
  Exact foreground authorization at acceptance requires mediation by the
  authoritative effect provider.
- Honor cancellation before dispatch. After dispatch, a timeout or stop may
  leave acceptance unknown. Reconcile against app state or the expected
  output before retrying, and let an acknowledged external effect finish
  unless the app exposes its own cancellation.

## Opt-in AT-SPI runner prototype

A saved `InvokeBoundNativeButton` instruction takes a `selector` value, a
`duration` value in milliseconds (1 to 5,000), and a preparation `body`.
The selector uses exact AT-SPI application, window and button names in
Window scope, for example
`app=blockwork-export-target;window=Export report;name=Commit export`.
The block only supports buttons. Saved files carry selector text. The editor
can display loaded instances, and the normal Native UI palette remains
available for fresh selector actions. This prototype has no palette entry
or picker. The recorded `workflow.json` is a saved example.

On Linux the runner checks the existing Native UI setting and permission.
It selects one visible frame and one visible button, then holds the unique
provider name, exact accessible ancestry and a single bus connection while
the body runs. A preparation error or stop prevents invocation. The lifetime
covers binding and dispatch. Expiry prevents dispatch, and the preparation
blocks keep their own wait and cancellation rules. When preparation
completes, the runner revalidates the exact references and consumes the
binding on an attempt. There is no fallback selector lookup. On other
platforms the prototype reports that it requires Linux AT-SPI.

A preflight refusal ends the strand or enters its authored catch branch.
A true or false AT-SPI reply and a missing reply after possible dispatch
produce distinct run-log entries. In all three cases the runner continues
to authored reconciliation. The sample macro waits up to two seconds for
the export and compares its content with the source. It issues the Commit
once. When authoring reconciliation, use app state or expected output
before any explicit retry or another invocation.

The driver reconstructs the `guarded` report from the runner's block
diagnostics, independently records GTK acceptance and compares output bytes.
For the replacement case it also records both KWin and AT-SPI references
around the authored barrier. The timing uses the run-log millisecond clock
and the reported clock conversion uncertainty. The acceptance budget starts
at dispatch return and belongs to the fixture observer.

The adapter covers a connected provider whose object paths remain stable
for each object's lifetime. It cannot detect path reuse within the same
provider. Separate validation and dispatch leave a race before toolkit
acceptance. KWin identity and focus are independent fixture evidence. Strict
compositor-to-accessibility binding and atomic foreground authorization
require mediation by a cooperating effect provider.

### Saved macro results

All 39 cases passed in three runs per scenario on KWin 6.8.3, GTK 3.24.52
and AT-SPI 2.62.2. The three guarded nominal runs and three deferred runs
verified the expected bytes inside the macro and in the driver. The three
guarded replacement runs refused the retired references before sending.
Neither dialog accepted Commit. The three baseline replacements still
accepted Commit on the decoy. The absent and expired cases sent no action.

Each deferred and ignored request received a true AT-SPI reply. Deferred
acceptance arrived a median 450.9 ms after the logged reply, beyond the
150 ms observation budget. The macro verified each deferred export and
timed out waiting for each ignored request's output. The clock conversion
uncertainty was at most 1.002 ms. This fixture exercises uncertain app
acceptance after a protocol reply. A missing protocol reply in flight
remains unmeasured.

### Earlier adapter-only results

At commit `c733e46`, the fixture driver owned binding and dispatch. On the
same KWin, GTK and AT-SPI versions, a three-repetition run passed all 39
cases. Each guarded nominal case produced one GTK Commit and one export
with the expected bytes. Each unguarded replacement accepted one decoy
Commit. Every guarded replacement refused the retired frame before sending,
with zero original or decoy Commits and no output. The median guarded attempt
took 4.0 ms through protocol reply in the nominal case and 0.34 ms through
refusal in the replacement case.

All three absent and expired cases sent no action. Both deferred and ignored
requests received `true` in all runs. Deferred Commits were accepted and
verified later, a median 450.2 ms after the adapter returned. The ignored
requests produced no observed acceptance or file. These cases exercise
uncertain application acceptance after a reply. A lost or timed-out reply
while a request is in flight remains unmeasured.

## Follow-up coverage

The blocking case uses an authored branch and a timed wait. Runner
cancellation interrupts that wait, and an accepted GTK request can still
write its file. Cancellation while an accessibility call is in flight,
nested priority, restart and output reconciliation need separate cases. The
benchmark uses one custom GTK export dialog. A native file chooser, another
application, visual-capture settings under load, provider queue age and
dropped observations require additional fixture coverage.
