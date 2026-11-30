# Visual portability benchmark

The maintenance relay fixture is a second external visual environment for
the saved controller blocks. A separate Xwayland process renders a scrolling
side view of a rail trolley and lift, mechanical glyphs in an instrument
panel, and a rail collapse. The world integrates held state sampled from the
real uinput device's evdev event stream. Its right-stick vertical axis moves
the trolley along the rail, its right-stick horizontal axis raises and
lowers the lift, and its left trigger deploys a shield. The timed cue baseline
uses a different scene, flat color cues, a forward axis and a face button.

## Run the benchmark

This requires Linux, KWin with Xwayland, `kdotool`, `dbus-run-session`, and
access to `/dev/uinput` and the resulting `/dev/input/event*` device. Both modes
start a private KWin session. The lock serializes device discovery across
local runs.

```sh
cargo build --locked -p blockwork-core --example reactive_route_fixture
flock /tmp/blockwork-visual-fixture.lock scripts/visual-benchmark.sh --visual-relay
flock /tmp/blockwork-visual-fixture.lock scripts/visual-benchmark.sh --authored-cue
```

Each run prints a JSON report and exits nonzero if a case fails. The same
serialized macro is round-tripped through the production strand runner in
all relay cases. It uses **Observe window**, **Steer observed window**,
a guarded **Gamepad trigger pulse**, and standard control and value blocks
inside **Run within**. The HTTP detector receives captured pixels and
recognizes the glyphs in the 256×144 viewport. The saved workflow has the
route, interruption, effect confirmation, and controller bindings. The
renderer never receives a command from the macro or detector adapter.
Window capture, focus validation, steering cadence, observation freshness,
pulse arbitration, and neutral acknowledgement use the production code.

| Case | Independent acceptance evidence |
| --- | --- |
| Direct delivery | Travel starts before the hazard renders. The guarded trigger interrupts steering, deploys the shield, and releases before movement resumes. The trolley physically docks. |
| Collapsed rail | The same early hazard must be handled. The rail then collapses while the trolley is en route. The macro observes the closure, selects the authored bypass, reaches the switch, ascends, traverses the upper rail, and descends to the dock. The renderer rejects forward motion through the collapse. |
| Lookalike warning | The preview omits the warning glyph's lower tip. The trolley docks on the direct rail with zero trigger frames. |

All three cases require a physical dock visit, a dock sign verified by the
macro, at least 300 ms of uninterrupted travel input, one runner neutral
acknowledgement, a neutral evdev frame within 225 ms of docking, and a
full kernel neutrality query after the run.
The detour must start climbing within 225 ms of reaching the switch. The
hazard permits 220 ms from the first X11 draw request to the trigger event,
requires at least 55 ms of held trigger with steering axes neutral, and
permits 225 ms from release to renewed trolley motion. Cue submission and
acknowledgement bracket X11 request processing. KWin compositing can lag
that bracket. The report includes the shield draw acknowledgement and
resumed motion sampled by the scene loop. Times use the host realtime
clock shared by the renderer and this evdev reader.

The route choice is restricted to this fixture's two authored paths. This
check uses synthetic signs and runs both environments through native Linux
KWin capture and evdev. It leaves other window systems, the graphical editor
authoring workflow, arbitrary route search, and Blockloom fixed-tick host
parity unqualified.

## Baseline results

Five private KWin sessions passed all 15 relay cases. All 15 arrived and
ended kernel neutral. Each detour took the upper route and each lookalike
trial produced zero trigger presses. The existing timed-cue benchmark passed
all nine response, expired-observation, and cancellation cases across three
separate sessions. The example's two automated tests also passed.

| Relay measurement | Samples | Range |
| --- | ---: | ---: |
| Cue draw submission to kernel trigger press | 10 | 37.3–63.2 ms |
| Kernel trigger press to shield draw acknowledgement | 10 | 59.7–63.3 ms |
| Trigger release to resumed motion | 10 | 18.2–116.9 ms |
| Reaching blocked junction to starting the lift | 5 | 63.6–74.0 ms |
| Longest uninterrupted travel command | 15 | 1.20–2.10 s |
| Physical dock to neutral evdev frame | 15 | 19.1–111.9 ms |

The collapse rejected forward input for 11–13 scene samples while the
controller picked up the switch sign. No trolley entered the collapsed rail.
