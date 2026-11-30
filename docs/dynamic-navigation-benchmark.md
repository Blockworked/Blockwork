# Dynamic navigation benchmark

This headless fixture uses a fixed-step scene with a rotating camera, local
landmark markers and two corridors to a goal. An obstruction appears on the
short route after the controller leaves the junction. The pixel cue closes
that authored graph edge. The navigator returns to the junction, follows the
upper corridor and approaches the same goal from the far side.

## Run the matrix

```sh
cargo test --locked -p blockwork-core --example reactive_route_fixture
cargo run --locked -p blockwork-core --example reactive_route_fixture -- --navigation \
    > target/dynamic-navigation.json
```

The command exits nonzero if a case fails its expected outcome. The suite
crosses three starting positions and camera angles with seven cases. It
applies a further camera rotation during each run. The report includes every
case, with event times in simulated ticks from the start of that case.

| Case | Expected evidence |
| --- | --- |
| Goal-only steering | No motion because the goal starts outside local view. Terminal result is cue loss. |
| Fixed waypoint route with obstruction | The scene rejects movement into the barrier and the route reaches its deadline. |
| Replanning strategy, clear route | Continuous travel through the junction and straight corridor, followed by arrival. |
| Unexpected obstruction | Acknowledged closure within one capture period, return to the junction, ordered traversal of all upper-corridor checkpoints, and arrival without attempting to enter the barrier. |
| Brief occlusion | Neutral input within one capture period, motion within one capture period of the reveal, then arrival. |
| Persistent cue loss | Same neutral bound, then terminal cue loss without arrival. |
| Stale frames | Repeated delivery of the last estimate with its original capture time. Motion stops at the freshness bound and the policy reports observation expiry. |

## Observations, actions and scoring

- The fixture renders 113×113 RGBA images, then uses the controlled visual
  fixture's flat-color detector to extract visible landmark offsets and an
  edge closure cue. The policy reads those estimates and the authored
  directed graph. Only the renderer, simulated input adapter and scorer
  access world coordinates. Landmark and edge identities are authored for
  this scene.
- The controller step represents 1/60 second. Capture occurs every third
  step. Steering uses the latest estimate for up to five ticks after
  capture, with waypoint changes confirmed by a new observation. Missing
  or expired estimates produce neutral input and allow 18 ticks for
  recovery. The run deadline is 150 ticks.
- The single simulated writer applies Blockwork's full logical gamepad
  state and maps the left stick from camera space to world space. The
  scorer reads the applied state and integrated position. It records
  movement between captures, out-of-corridor commands, attempted entries
  into the barrier and physical visits to checkpoints. Arrival requires
  the policy result and a physical goal visit. Final controller state
  must be neutral in every case.
- Timing measures simulation steps. Native leases, KWin capture, kernel
  event timing, reaction to moving hazards and a second visual environment
  remain separate qualifications. The external timing fixture covers
  existing KWin and evdev checks.

## Baseline results

All 21 cases met their expected outcomes. The two successful travel routes
moved on every tick from start to arrival. The brief-occlusion runs paused
for 15 ticks and moved on every other tick. All cases ended with simulated
neutral input, zero out-of-corridor commands and zero active commands after
observation expiry.

| Outcome | Three starts |
| --- | --- |
| Clear route arrival | 57–63 ticks, with 38–42 moving ticks between captures |
| Detour arrival | 105–111 ticks, with 70–74 moving ticks between captures |
| Obstruction to route change | 2 ticks in each run, zero barrier attempts |
| Brief occlusion | Neutral after 2 ticks, resumed 2 ticks after reveal, arrived in 72–78 ticks |
| Persistent loss | Neutral after 2 ticks, terminal cue loss at tick 36 |
| Repeated stale estimates | Neutral at tick 21, terminal observation expiry at tick 39 |
| Goal-only control | Stopped at tick 18 with zero movement |
| Fixed-route control | Reached tick 150 with 127–133 rejected barrier entry attempts |

Two runs on the same build produced byte-identical JSON. The SHA-256 of the
report was `dc36f05233ff3a7fd1b3b904606fb6781e496e28debe1b1b1a2cf0275d54fa9b`.
