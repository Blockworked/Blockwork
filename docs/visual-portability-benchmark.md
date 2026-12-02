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

## Sustained relay

```sh
cargo build --locked -p blockwork-core --example reactive_route_fixture
flock /tmp/blockwork-visual-fixture.lock scripts/visual-benchmark.sh --sustained-relay
```

The sustained mode runs one saved macro under one 18-second **Run within**
scope, with one gamepad lease, in one renderer window. It completes the direct,
detour, and lookalike deliveries in that order. The same route and hazard
logic runs on every leg. At each dock, the macro verifies the sign and
commands neutral. When the renderer independently confirms physical arrival
and kernel neutral, it presents the next delivery in the same window. The
existing `--visual-relay` mode instantiates a fresh saved macro and renderer
for each case.

On the fourth leg, the scene notifies the driver after physical movement
starts. The driver cancels the saved macro and observes the controller for
at least 250 ms. The test requires the active leg to end short of the dock,
a neutral frame within 100 ms of cancellation, one runner neutral
acknowledgement, and no new active evdev reports on the observed controls
after the recorded stop request. It also queries the full final device state. The stop timestamp precedes setting the runner's cancellation
flag. Held input can still take time to reach neutral.

The saved macro logs the source, generation, frame ID, and age of each
accepted observation. It also logs any unavailable observations it receives.
The report counts sequence gaps within the one capture stream. These are
published frames that the macro skipped, which can include frames
intentionally passed over by the freshness barrier. The count does not
measure raw compositor or capture failures. The direct, detour, and
lookalike legs retain their independent scoring thresholds.

The driver samples Linux process RSS, thread count, and cumulative CPU ticks
for the runner process, including its observation and HTTP detector workers,
and the renderer process separately. Samples are taken about every 500 ms
and once after cleanup. They exclude KWin. Each leg retains at most 128
changed evdev frames and the driver retains at most 40 resource samples.
The saved loop allows 180 observations and the renderer has a 23-second
evidence deadline. The benchmark fails if any changed controller frame was
omitted in this mode.

The deliveries share a live runner and observation stream. The fixture
starts each next delivery from a new rail origin after it sees neutral.
This is a short multi-goal check with a stop during movement. Visual
process-restart recovery, a deliberate stale feed during the multi-goal
run, longer resource soaks, and portable workflow packaging remain open.

### Sustained baseline results

Three private KWin runs completed all nine deliveries and stopped while
moving on the fourth leg each time. The macros ran for 8.84–8.85 seconds.
The final kernel neutral frame arrived 0.88–3.91 ms after cancellation,
with no new active reports on the monitored controls during the 321–323 ms
stop observation windows. Each run recorded 87 accepted observations and
two skipped published frame IDs. The oldest accepted observation among
the three runs was 8.18 ms. No unavailable observation or omitted changed
evdev frame was reported.

Each run recorded 19 resource samples. After the first half second, the
runner sampled 42,504–43,396 KiB RSS and 14 threads. The renderer sampled
23,616–24,156 KiB RSS and two threads. The runner sampled six threads after
cleanup. Across the roughly nine-second samples, accumulated CPU time was
1.23–1.44 seconds for the runner and 1.15–1.17 seconds for the renderer.
These are observations from a short isolated fixture run.

The fresh-run relay and the original timed-cue benchmark passed all three
cases each. The original authored pulse and steering checks also passed.

### Minutes-scale relay soak

```sh
cargo build --locked --release -p blockwork-core --example reactive_route_fixture
BLOCKWORK_VISUAL_PROFILE=release flock /tmp/blockwork-visual-fixture.lock \
    scripts/visual-benchmark.sh --sustained-relay-soak
```

The soak repeats the three relay cases 15 times inside one invocation of the
serialized strand. The **Run within** scope has a 165-second deadline and the
test requires at least 120 seconds before stopping. One controller session
and lease own the same uinput device for the whole scope. Dock commands make
the controller neutral without ending the scope. The renderer resets each
new delivery in its existing window and the accepted observation keys must
keep one source and generation with strictly increasing frame IDs. The
cancellation leg starts after all 45 deliveries. It uses the same independent
evdev stop checks as the short regression.

The driver polls the existing 300-entry activity ring twice per second.
The soak fails if entry sequence numbers reveal lost log entries. It counts
all accepted observations and all unavailable statuses, including
`staleFrame`, and measures the oldest accepted frame and gaps between
accepted frame IDs. Only the first and last eight accepted frame records
appear in the soak report. Each leg retains at most 128 changed evdev
frames. The report includes at most 40 resource samples. Soak samples are
taken every five seconds, with a separate sample after runner cleanup.
Process samples cover the fixture runner and its workers and the fixture
renderer. They exclude the compositor and Xwayland.

#### Native release results

Two 640×480 private KWin sessions with Mesa `f7dd61f78f` completed all 90
deliveries. The production capture region was 256×144. Each session
accepted observations from a single capture generation and stopped on
the 46th leg once the trolley had started moving.

| Measurement | First run | Second run |
| --- | ---: | ---: |
| Run time | 130.453 s | 130.586 s |
| Accepted observations | 1,276 | 1,277 |
| Skipped published frame IDs | 29 | 29 |
| Stale-frame results | 0 | 0 |
| Oldest accepted frame | 33.76 ms | 27.62 ms |
| Cancellation to independent neutral event | 0.986 ms | 1.022 ms |
| Evdev watch after cancellation | 322.97 ms | 321.73 ms |
| Runner RSS, early to late | 21,472 to 21,660 KiB | 21,380 to 21,588 KiB |
| Renderer RSS, early to late | 10,980 to 11,020 KiB | 10,944 to 10,984 KiB |
| Runner CPU time through cleanup | 5.40 s | 6.04 s |
| Renderer CPU time through cleanup | 2.16 s | 2.23 s |

Each run recorded 28 resource samples. The early and late samples came
from around 5 and 130 seconds. The runner had 14 threads at both points
and six after cleanup. The renderer retained two threads. Each JSON
report was under 120,000 bytes. There were zero omitted run-log entries,
zero omitted changed controller frames, and zero new active evdev
reports on the monitored controls after cancellation. The final query
found the full gamepad neutral in both trials.

Three 1440×960 private sessions with the same renderer version stopped
after 56.069 to 101.869 seconds, with 19 to 34 complete deliveries. The
production focus watchdog revoked output when a focus sample aged out.
All three runs acknowledged neutral and independently checked full
kernel neutrality. Those runs ended before the planned cancellation.
Focus freshness and stale observation results use separate checks.
The successful trials qualify the compact private setup. The difference
between the two output configurations does not establish the cause of the
focus delays.

## Portable dock check

This fixture packages the relay's dock-sign observation as **Check relay
dock**. It uses the relay glyph detector, the production localhost PNG
request and detection response, and the runner's
`blockwork.observation.v1` record. Run it on Linux with the Rust toolchain
and the normal native Blockwork build dependencies. It binds a private
temporary profile and loopback detector and supplies a synthetic
256×144 relay frame. It needs no compositor session or controller device.

```sh
cargo build --locked -p blockwork-core --example reactive_route_fixture
out=$(mktemp -d)
target/debug/examples/reactive_route_fixture --portable-relay-pack "$out/artifacts" > "$out/report.json"
```

The fixture writes three native files. `relay-dock.blockwork` carries the
manual-run entry, the installed v1 pack and its initial settings.
`relay-dock-v1.blockpack` carries the custom block body and its settings
interface. `relay-dock-v2.blockpack` keeps the same pack and block IDs and
changes the shipped minimum confidence from 50 to 60.

The headless import uses the same bundle reader, disk persistence,
capability scan, pack merge and strand runner as the app. It creates a
fresh macro ID, leaves the imported macro restricted, binds the detector
URL in the destination profile and changes minimum confidence to 75. It
reloads the saved macro for each run. The same profile exercises:

- Detector URL unset. The block reports the missing setting before trying
  to capture a frame.
- Screen access withheld. **Run within** refuses the observation at the
  block before any capture or provider request.
- Screen access granted. The provider identifies the dock sign in the
  uploaded frame and the saved workflow logs one match.
- A v2 pack merge into the installed macro. Both user settings survive
  the merge and disk reload, and the updated block runs.
- Local detector stopped. The observation yields `providerError` and
  zero matches, with a connection failure attributed to the observing
  block in the same run log.

A block pack exports selected custom block bodies and custom block
dependencies. Its reader drops any entry strands. A macro bundle carries
runnable macro graphs, including installed pack bodies and settings.
Bundle imports create new macro IDs. Upgrade the existing workflow by
installing its v2 block pack into that macro.

Neither format has a provider manifest, package-level permission grants,
asset installation, provider protocol negotiation, or automatic workflow
upgrades. The required `screen` capability comes from the block scan.
The built-in HTTP detector permits loopback URLs only, has no redirect
or proxy support and uses the block's screen grant. The fixture wires its
own detector URL after import. It exercises the headless install path,
with a fixture frame source in place of window resolution and without
the graphical review dialogs.

Four clean-profile trials passed all five cases. Each trial sent two PNG
requests, one for the v1 run and one after upgrading to v2. The bundle and
both packs used container version 1. The installed settings in the bundle
use macro format version 7. In all four trials the stopped provider returned
a connection refusal and the runner recorded it as `providerError`.

### App import and update

A separate clean-profile check passed the generated files through Blockwork's
app commands. The bundle review listed only the guarded screen capability.
Accepting without selecting it created a fresh macro ID with no grants. The
imported detector URL was empty. The pack settings command saved the local URL
and changed minimum confidence to 75. Screen denial stopped the observation
before capture and pointed to Macro settings > Permissions.

The local v2 file review listed **Check relay dock** as a replacement. After
confirming and reopening from disk, the same macro had v2, both edited settings
and its prior screen grant. The app's manual run task used a synthetic frame
and a loopback detector response. v1 and v2 each sent one PNG and reported one
dock match. An empty detector URL pointed to the pack settings. Stopping the
provider produced a connection refusal attributed to the observing block,
`providerError` and zero matches.

Qt Quick tests on Qt 6.12.1 exercised the import review's default and explicit
grants. A separate offscreen check used the app's state snapshots to open the
bundle review, v2 replacement review and reopened pack settings. Native file
pickers, daemon startup and capture from a compositor window remain to be
checked together.
