# Stopping a sound on Linux

When **Play sound** waits for a file, Stop interrupts the player for that
strand. A second macro can keep playing the same file. A sound started without
waiting can continue after its macro ends.

This applies to direct launches of `pw-play`, `paplay` and `aplay`. The runner
checks the strand's stop flag before launch and while waiting. It owns just
the child it started. If termination fails, the runner logs the problem and
keeps waiting for that child. Only a launch failure tries the next player.
A player that exits unsuccessfully still reports an error to Try or Retry.

The 10 ms polling interval follows wall time at any macro speed. Launch,
process cleanup and buffered audio can take longer. Play sound remains
unavailable inside Run within. The Flatpak host wrapper, Windows and macOS
keep their existing behavior.

## Linux output check

The local check for study 298 used a private PipeWire 1.6.12 sink at 48 kHz. In 30 trials per
player, Stop came halfway through a ten-second file. The first two timing
columns show the 95th percentile after Stop. The last column compares 30
pairs of successful 10 ms cues against the previous runner, one player at a time.

| Direct player | Run ended | Last recorded buffer | Added time, median / p95 |
| --- | ---: | ---: | ---: |
| pw-play 1.6.12 | 20.3 ms | 42.4 ms | 1.8 / 22.6 ms |
| paplay 17.0 | 20.2 ms | 42.4 ms | 8.5 / 29.5 ms |
| aplay 1.2.16 | 20.3 ms | 42.9 ms | 3.7 / 10.1 ms |

All 90 overlap checks preserved both other markers. Under concurrent load,
short-cue differences exceeded the study's 30 ms target for pw-play and
paplay. A control comparing two runs of unmodified paplay also reached
42 ms at p95. Measure target machines separately.

## Reproducing the checks

Run the focused tests and copy the path of the app test executable from Cargo.

```sh
cargo test --locked -p blockwork-core --no-default-features --lib -- sound:: waited_sound
cargo test --locked -p blockwork-app --lib -- macro_runs::waited_sound
cargo test --locked -p blockwork-app --lib --no-run
```

The same-file test starts three local stand-ins. It checks the two surviving
processes, a held test key, the run log and child cleanup. The output test
requires Linux, Bubblewrap, Python 3, D-Bus, PipeWire and WirePlumber.
Install the selected player and its PipeWire adapter for PulseAudio or ALSA.

```sh
scripts/test-waited-sound.py "$app_test" --player pw-play --count 30
```

Repeat with `paplay` and `aplay`. For paired comparisons pass `--reference`
with the same app tests built against the previous core in a separate target
directory. The script alternates the order of the two binaries. It checks a
missing device, a ten-second cue, two overlapping survivors and a 10 ms cue.
It records only a private null sink and gives the app an in-memory keyboard.

Each row reports total run time, time from Stop to key release, observed run
end and the last monitored buffer in milliseconds, then frame counts for
the selected, other and detached voices. Only total run time and frame
counts apply to short cues. The monitor includes server and capture latency.
These checks exercise the named app commands without a desktop, an installed
daemon or a physical output.
