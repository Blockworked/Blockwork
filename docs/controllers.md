# Controllers

Blockwork reads physical game controllers for triggers and reporters, can
record them, and on Linux can play controller input back through a virtual
gamepad. Everything here is off until it's turned on in
Settings > Input.

The code lives in `blockwork-model/src/input/gamepad.rs` (logical controls,
deadzone, hysteresis), `blockwork-core/src/input/controllers.rs` (the reader),
`blockwork-app/src/watch/controllers.rs` (triggers),
`blockwork-core/src/input/virtual_gamepad.rs` and `native_gamepad.rs`
(virtual output), `blockwork-core/src/macros/runner/pad.rs` and
`controller.rs` (sharing the controller inside Run within) and `blockwork-core/src/recording/controller.rs` (recording).

## Logical controls

Blocks name controls by position, not by a device's own numbering, so one
macro works with different brands:

- Buttons: `South`, `East`, `North`, `West` (the four face buttons, by where
  they sit), `LeftShoulder`, `RightShoulder`, `LeftStick`, `RightStick` (stick
  clicks), `Select`, `Start`, `Mode`, `DPadUp`, `DPadDown`, `DPadLeft`,
  `DPadRight`.
- Axes: `LeftX`, `LeftY`, `RightX`, `RightY` from -1 to 1, and
  `LeftTrigger`, `RightTrigger` from 0 to 1.

## Choosing a controller

A block's controller slot holds a **profile**: the controller's model id and
name. An empty slot means "the only controller connected". The controller
picker lists what's connected now. If two identical controllers are
connected, a profile matches both, and the block reports an error instead of
guessing; disconnect one, or pick by another profile. Blockwork's own virtual
gamepad is never listed.

## Triggers

- **When controller button is pressed/released** fires on each change,
  including presses shorter than the poll, in order.
- **When controller connects/disconnects** fires when the profile appears or
  goes away.
- **When controller axis crosses its threshold** fires when the axis's
  distance from center (after the deadzone) reaches the threshold (0.05 to
  1), or falls back below it. An axis counts as above from the threshold and
  stays above until it drops 0.05 below it (halfway down for thresholds under
  0.1), so a noisy stick resting near the threshold fires once.

A state that was already true when a strand appeared, when Blockwork started
or when a controller (re)connected is a baseline, never a trigger. A
disconnected controller's buttons and axes are unknown rather than released:
unplugging while holding a button fires only the disconnect trigger, and
plugging back in with the button held fires only the connect trigger. If
events arrive faster than they can be handled, the queue is dropped and
triggers resynchronize without replaying stale presses; the run log says so.

The **deadzone** setting (default 12%) zeroes small stick movement near the
center and rescales the rest, so the output is still continuous from 0 to 1.

## Virtual controller output (Linux)

The controller blocks (press/release/click a button, set a stick, set a
trigger, reset) drive one virtual gamepad, "Blockwork Virtual Gamepad",
created through `/dev/uinput`. It needs Virtual controller output turned on
and write access to `/dev/uinput`. Windows and macOS have no virtual
controller output; the blocks report that.

One strand owns the virtual gamepad at a time. When that strand stops, is
paused, fails to send, or the setting is turned off, every button is
released and every stick and trigger is centered.

Use a **pulse controller button**, **pulse controller stick** or
**pulse controller trigger** block set to **on its own** for a standalone
action of 1 to 1,000 ms, alone in a strand or inside **Run within**. A trigger amount of 0 is released and 1 is fully
pressed. Each pulse takes its own lease and waits for the backend to
acknowledge neutral before the strand continues. If cleanup stalls, the
lease stays reserved until the backend finishes resetting.

New button and trigger pulses default to **observed window focused** in the
editor. Place a fresh **Observe Window** before each guarded pulse. The pulse
consumes that result and stops if the observation expires or the target's
focus can no longer be verified.

Linux checks cancellation and expiry immediately before submitting a bounded
controller frame. If a write has already entered the kernel, cleanup waits
for it to return. The controller stays reserved until the backend
acknowledges neutral.

## Recording

With **Record controller input** on (Recording settings, needs controller
input), the Record button records the first controller that changes. Button
changes become press and release blocks; sticks and triggers become set
blocks, kept to two decimals and sampled at most every 16 ms. Movement inside
the deadzone isn't recorded. A recording that ends with a button held or a
stick off center ends with a reset block, so playback never leaves the
virtual gamepad pressed. Recorded blocks play back through the virtual
gamepad, so they need Linux to replay.

## Starter template

**Controller to keyboard** holds Space while the controller's bottom face
button is held: two strands, one on press and one on release.

## Limits

- One virtual gamepad; force feedback and motion sensors aren't read or sent.
- Physical controllers are read through gilrs (evdev on Linux, XInput and
  Windows.Gaming.Input on Windows, IOKit on macOS).
- Disconnect/reconnect, hot plugging and multi-controller setups are covered
  by tests with simulated devices; they still need qualification on real
  hardware.


## Steer using window observations

Put **Steer observed window** inside **Run within**. Before each steering
update, run **Observe window** for the same target and use its result to
choose the stick positions. Pick **left stick** or **right stick** to leave the
other one alone. The controller worker keeps sending the latest state between
observations and skips superseded ones before submission.

Steering ends on scope exit, stop, pause, lost focus, or a change in capture
source or generation. Each command expires at the earlier of the
observation's age limit or 250 ms after capture. When the session expires,
use a new scope and observe again before steering.

## Use the whole controller at once

Inside one **Run within**, every controller block works on the same
controller state, and each block changes only its own control:

- **virtual controller button**, **stick** and **trigger** hold what they set
  until another block changes it. A click is a 50 ms tap.
- **Steer observed window** moves the sticks it names.
- A pulse set to **with other input** or **over other input** takes one control
  for its time and gives it back. The macro goes on at once, and the control is
  released on time even if the loop is busy.
- **reset virtual controller** lets go of everything, running pulses too.

So a loop can hold a trigger to lock on, keep steering, and tap a button:
observe, steer, and add a pulse with other input when the picture calls for it.

When two blocks want the same control, the higher one wins:

1. a pulse **over other input**
2. a pulse **with other input**
3. what is held or steered

Within a level the newest block wins. Each stick, trigger and button is decided
by itself, so a dodge that takes the left stick leaves the right stick, the
triggers and the buttons alone. When a pulse ends, its control goes to whatever
the lower levels want by then, which is the latest steering, not the steering
from before. A covered pulse keeps counting down and never starts late.

- Pulsing a control again before its time is up starts the time over, so a
  button pulsed in every pass of a fast loop stays down. Add a wait to tap it
  repeatedly.
- A button pulse can also be **released**, to let go of a held button for a
  moment, such as dropping a charge to dodge.
- A pulse **on its own** is different: it lets go of everything, has the whole
  controller, and makes the macro wait. Hold things again after it.

The first of these blocks needs a fresh **Observe window**. Later holds and
pulses may use the picture the controller is already running on, and a newer
one keeps the controller going. Steering always needs a picture it hasn't used.
If only holds and pulses keep looking, steered sticks center 250 ms after the
picture they were chosen from. If nothing looks for that long, the whole
controller is released.

Leaving **Run within** for any reason releases holds and ends pulses early:
the end of its blocks, its time limit, stop, pause, an error, lost focus, an old
picture or a crash. Wait inside it if the last pulse should finish. Nothing
carries over to the next run.

The run log records the end reason and backend neutral acknowledgement
separately. A native write that already passed authorization can still finish
after revocation. The lease stays reserved through reset, including when the
runner has already reported neutral pending.

## Look more often

**Observe window** looks about 10 times a second. For a macro that reacts to
a moving picture, add **looks per second** to the block and set the most
looks you want, from 10 to 120. Blockwork then takes and searches the next
picture while your blocks use the last result.

The number is a limit, not a promise. The slowest of taking the picture,
finding objects and running your blocks sets the real rate, and Blockwork
always uses the newest picture rather than working through old ones. More
looks use more of the computer, so leave the option off where 10 are enough.
A loop that counts its passes finishes sooner with it on.

A picture taken ahead is used only when the blocks since the last look were
logic, variables, lists, logging, **Steer observed window**, or holds and
pulses that run along with steering. After any other block, such as a pulse on
its own, a mouse click or a wait, the next look takes a new picture, so it
shows what that block did. Blocks in other strands don't count, so keep the
ones that change the window in the same strand.

Each result has these numbers, in milliseconds:

| Key | Meaning |
| --- | --- |
| `delayMs` | From the start of taking the picture until your macro got the result |
| `frameAgeMs` | The same, from when the picture was finished |
| `captureMs` | Taking the picture |
| `queueMs` | The picture waiting for the detector |
| `detectMs` | Finding objects |
| `holdMs` | The result waiting for your macro |
| `intervalMs` | Since the picture before (not on the first look) |

`skippedFrames` counts pictures that were taken but never used. When a strand
ends, Blockwork's log shows its rate and average times.
