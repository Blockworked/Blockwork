# Controlled visual control benchmark

The benchmark runs a synthetic Xwayland scene in a private KWin session. It captures the window through KWin ScreenShot2 and uses Blockwork's latest-frame and bounded-observation workers. A separate renderer process claims a new uinput controller and reads its evdev event stream. It integrates held axes over time, rotates the view, hides the target for 200 ms, and shows a timed cue. A qualified controller response changes the rendered scene. The existing standalone and authored route fixtures are available as separate regression modes.

## Run the benchmark

This requires Linux, KWin with Xwayland, `kdotool`, `dbus-run-session`, and access to `/dev/uinput` and the resulting `/dev/input/event*` device. Run the sessions serially so each instance can identify its new controller.

```sh
cargo build --locked -p blockwork-core --example reactive_route_fixture
cargo test --locked -p blockwork-core --example reactive_route_fixture

mkdir -p target/visual-benchmark
for run in 1 2 3; do
    for interval in 20 50 100; do
        for load in 0 1; do
            scripts/visual-benchmark.sh "$interval" "$load" \
                > "target/visual-benchmark/baseline-$interval-$load-$run.json"
        done
    done
    for hz in 30 60; do
        scripts/visual-benchmark.sh 50 1 "$hz" \
            > "target/visual-benchmark/paced-$hz-normal-$run.json"
    done
done
for hz in 30 60; do
    for case in cancel stall focus delay; do
        scripts/visual-benchmark.sh 50 1 "$hz" "$case" \
            > "target/visual-benchmark/paced-$hz-$case.json"
    done
done
scripts/summarize-visual-benchmark.py target/visual-benchmark/*.json

scripts/visual-benchmark.sh --external
scripts/visual-benchmark.sh --external-macro
scripts/visual-benchmark.sh --authored-controller
```

The authored controller check pre-opens the virtual device, runs a serialized
macro with a fresh observation before each button, trigger and stick pulse,
and verifies the resulting evdev frames and final kernel neutral state.

The first argument is the requested capture interval in milliseconds. The second is the number of additional detector workers consuming the same latest-frame producer. The optional cadence selects output after each observation, or a separate output worker at 30 or 60 Hz. Additional workloads include operator cancellation, a 600 ms detector stall, focus transfer to another window of the renderer, and a 240 ms delay after lease admission and before native submission. This delay uses the same injection point as the original probe. Controller events in every external benchmark report come from kernel evdev.

## Trace and acceptance

- Each accepted observation carries the capture source, generation and sequence, plus a renderer frame ID decoded from pixels. The reports timestamp capture start and completion, detector start, decision, requested controller state, backend acknowledgement and expiry. Output ticks re-use the latest estimate until a fresh estimate replaces it or its age expires. The output worker skips elapsed ticks and retains no pending command queue.
- The independent renderer reports X11 image submission and acknowledgement, kernel event time at the changed-state `SYN_REPORT`, userspace input receipt, the first cue effect, and a final full controller state query. Kernel timestamps use `CLOCK_MONOTONIC` and the controller process brackets its `Instant` conversion with that same clock. The publication bracket records X11 processing uncertainty. KWin compositing and scanout can lag that bracket. Treat cue timings as latency from the X11 renderer, and use renderer frame IDs to see which capture contained the cue.
- The summary reports nearest-rank p50, p95 and maximum with a sample count. Cue-to-input has one sample per responding run. Changed writes can be joined with evdev when the axes and write interval both match. The kernel coalesces unchanged axis values, so repeated output ticks do not produce independent event samples. Sequence gaps count superseded published captures between accepted observations. Repeated renderer samples count separate captures of the same rendered content.
- The scene allows 240 ms between cue publication and a recognized response. Only an estimate captured in the last 180 ms can drive the controller. Paced writes also expire after at most three output periods. The normal pass requires continued travel, a visible cue and effect, reacquisition after occlusion, heading correction and independent neutral evidence. Fault checks allow 60 ms after cancellation, 195 ms after the detector stalls and 120 ms from the focus transfer request for kernel neutral.
- The delay report records the rejected command's expiry and when the delay starts and releases. It checks that evdev was active before the delay and contains no new non-neutral frame at or after expiry. A passing delay case also requires kernel neutral within 195 ms of injection, the same budget used by the original probe. `neutral_reset_status` reflects what the controller worker observed when it stopped. The earlier evdev timestamp can confirm cleanup while that worker is still blocked.
- Driver CPU includes capture, inference, focus probes and output in the parent fixture process. It excludes KWin and the renderer. The capture interval remains a requested cadence. The summary exposes capture time and missed output ticks for interpreting effective cadence.

## Qualification limits

The paced prototype renews the existing Blockwork lease. It uses Blockwork's KWin window resolution for a fixture-local identity watcher with a 100 ms freshness bound. Integration with the runner's private focus guard and lifecycle stays open.

Linux checks command expiry and revocation under submission authorization after acquiring the uinput device lock. It sends the frame, including `SYN_REPORT`, in one write. Reset uses the same authorization lock and can run during a preparation delay before the writer acquires it. Cancellation cannot recall a submitted write. The controller can still emit late or remain non-neutral if submission stalls after authorization. The lease stays reserved while reset is pending and quarantines reset failures. The adversarial unit test models the stall after authorization. The external delay case exercises the earlier stall with real kernel output.

The renderer and detector use flat synthetic colors and a stable small image. This workload measures the control and timing path. Route replanning, portability to a second visual environment, production capture budget selection, and gameplay qualification need separate evidence.

Use `scripts/visual-benchmark.sh --authored-steering` to run the serialized
**Steer observed window** document under private KWin. It requests three
headings from separate observations, holds a constant forward axis, and then
exits the bounded scope. The trace contains independent evdev state changes
with kernel timestamps and the runner's neutral acknowledgement. Repeated
unchanged reports may be filtered by evdev. The bounds and native-write
faults are exercised separately by the controller integration test.

The [visual portability benchmark](visual-portability-benchmark.md) runs the
same saved observation, steering and guarded effects in a separately rendered
rail scene with different controls, an observed route closure and a
physically scored dock visit.

The [dynamic navigation benchmark](dynamic-navigation-benchmark.md) adds a
fixed-step headless mode for route selection and recovery.
