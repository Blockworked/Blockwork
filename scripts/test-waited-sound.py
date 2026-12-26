#!/usr/bin/env python3
"""Run the Linux named Stop fixture with a private PipeWire monitor and no hardware."""

import argparse
import array
import math
import os
from pathlib import Path
import re
import select
import statistics
import struct
import subprocess
import time
import wave

SINK = "blockwork-fixture"
CONFIG = """
context.objects = [
 { factory = adapter
   args = {
     factory.name = support.null-audio-sink
     node.name = "blockwork-fixture"
     media.class = "Audio/Sink"
     audio.position = [ FL FR ]
     audio.rate = 48000
   }
 }
]
"""
PLAYERS = ("pw-play", "paplay", "aplay")


def clip(name, ms, left, right):
    frames = ms * 48
    pulse = b"".join(struct.pack("<hh", left * sign, right * sign) * 24 for sign in (1, -1))
    with wave.open(name, "wb") as output:
        output.setparams((2, 2, 48000, frames, "NONE", ""))
        output.writeframes(pulse * ms)


def read_monitor(monitor):
    if not select.select([monitor.stdout], [], [], 2)[0]:
        raise RuntimeError("Missing audio buffers: check the private PipeWire sink")
    chunk = os.read(monitor.stdout.fileno(), 8192)
    if not chunk or len(chunk) % 8 != 0:
        raise RuntimeError("Missing stereo frames: check the private monitor")
    return time.time_ns() // 1000, array.array("f", chunk)


def launch(binary, mode):
    # Each executable sees just one provider. Previous launch choices fail naturally.
    return subprocess.Popen(
        [binary, "--ignored", "--exact", "macro_runs::waited_sound::private_output", "--nocapture"],
        stdout=subprocess.PIPE, text=True,
        env={**os.environ, "PATH": os.getcwd(), "BLOCKWORK_AUDIO_FIXTURE": mode},
    )


def trial(binary, mode, monitor):
    short = mode == "short"
    stop_frame = 240000 if mode == "solo" else 9600
    clip("a.wav", 10 if short else 10000, 4096, 0)
    Path("stop").unlink(missing_ok=True)
    process = launch(binary, mode)
    limit = time.monotonic() + 15
    a = b = d = last = quiet = 0
    while time.monotonic() < limit:
        received, samples = read_monitor(monitor)
        left = sum(abs(x) > 0.05 for x in samples[::2])
        if left:
            last = received
            a += left
        right = list(map(abs, samples[1::2]))
        # B and detached D have magnitudes 1/8 and 1/2 and may overlap in either phase.
        b += sum(0.06 < x < 0.19 or 0.31 < x < 0.44 or x > 0.56 for x in right)
        d += sum(x > 0.31 for x in right)
        if not short and a >= stop_frame and not Path("stop").exists():
            Path("stop").touch()
        quiet = 0 if left or max(right) > 0.05 else quiet + len(right)
        if process.poll() is not None and quiet >= 4800:
            break
    else:
        raise RuntimeError("Fixture timed out: check the player and audio server")
    output = process.stdout.read()
    if process.returncode != 0:
        raise RuntimeError(f"Named run failed: inspect the test output\n{output}")
    timing = re.search(r"TIMING (\d+) (\d+) (\d+) (\d+)", output)
    if timing is None:
        raise RuntimeError("Missing timing markers: run the blockwork-app test executable")
    start, stop, released, ended = map(int, timing.groups())
    expected = (36864, 27648) if mode == "overlap" else (0, 0)
    if short:
        valid_a = a == 480
    elif binary == "/tmp/reference":
        valid_a = a == 480000
    else:
        valid_a = stop_frame <= a < 480000
    if not valid_a or (b, d) != expected:
        raise RuntimeError(f"Unexpected audio: check {mode} A={a}, B={b}, D={d}")
    return ((ended - start) / 1000, (released - stop) / 1000, (ended - stop) / 1000,
            max(0, last - stop) / 1000, a, b, d)


def percentile(values):
    return sorted(values)[math.ceil(0.95 * len(values)) - 1]


def exercise(player, count, modes, reference):
    os.chdir(os.environ["HOME"])
    config = Path(".config/pipewire/pipewire.conf.d/90-test.conf")
    config.parent.mkdir(parents=True)
    config.write_text(CONFIG)
    Path(player).symlink_to(f"/usr/bin/{player}")
    if "no-device" in modes:
        clip("a.wav", 10000, 4096, 0)
        process = launch("/tmp/candidate", "error")
        output, _ = process.communicate(timeout=15)
        if process.returncode or "TIMING " not in output:
            raise RuntimeError(f"No-device test failed: inspect the run output\n{output}")
        print(player, "no device, caught playback failure after retry")
        modes = [mode for mode in modes if mode != "no-device"]
        if not modes:
            return
    # Align the two markers with whole 1024-frame PipeWire buffers.
    clip("b.wav", 768, 0, 4096)
    clip("d.wav", 576, 0, 16384)
    for program in ["pipewire", "wireplumber"] + (["pipewire-pulse"] if player == "paplay" else []):
        subprocess.Popen([program], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(100):
        result = subprocess.run(["pw-cli", "ls", "Node"], capture_output=True, text=True)
        if SINK in result.stdout:
            break
        time.sleep(0.05)
    else:
        raise RuntimeError("No test sink: check the private PipeWire configuration")
    time.sleep(0.4)
    monitor = subprocess.Popen([
        "pw-record", "--properties", "{ stream.capture.sink = true }", "--target", SINK,
        "--rate", "48000", "--channels", "2", "--format", "f32", "--raw", "-",
    ], stdout=subprocess.PIPE)
    read_monitor(monitor)
    for mode in modes:
        rows, extra = [], []
        for i in range(count):
            pair = ["/tmp/candidate"]
            if reference and mode != "overlap":
                pair.append("/tmp/reference")
            if i % 2:
                pair.reverse()
            results = {}
            for binary in pair:
                values = trial(binary, mode, monitor)
                results[binary] = values
                print(player, mode, i, binary, *values, flush=True)
            rows.append(results["/tmp/candidate"])
            if mode == "short" and reference:
                extra.append(rows[-1][0] - results["/tmp/reference"][0])
        if mode != "short":
            release, end, silence = (percentile([r[k] for r in rows]) for k in (1, 2, 3))
            print(player, mode, "p95 ms to release, end and silence", release, end, silence, flush=True)
            if max(end, silence) > 150:
                raise RuntimeError("Slow Stop: inspect the matching child and sink")
        elif extra:
            print(player, "short added median and p95 ms", statistics.median(extra), percentile(extra), flush=True)
            if statistics.median(extra) > 15 or percentile(extra) > 30:
                raise RuntimeError("Slow completion: check short cue overhead")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="blockwork-app lib test executable")
    parser.add_argument("--reference", type=Path, help="Same fixture compiled with stock playback")
    parser.add_argument("--player", choices=PLAYERS, default=PLAYERS[0])
    parser.add_argument("--count", type=int, default=1)
    parser.add_argument("--mode", choices=["solo", "overlap", "short", "no-device"], action="append")
    args = parser.parse_args()
    if args.count < 1:
        parser.error("Invalid count: use a positive integer")
    path = Path("/usr/bin", args.player)
    if not path.is_file():
        parser.error(f"Missing player: install {args.player}")
    bind = []
    if args.reference:
        bind = ["--ro-bind", args.reference.resolve(strict=True), "/tmp/reference"]
    subprocess.run([
        "bwrap", "--unshare-all", "--die-with-parent", "--ro-bind", "/", "/",
        "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/run", "--tmpfs", "/tmp",
        "--tmpfs", "/home", "--dir", "/tmp/fixture", "--chdir", "/tmp/fixture",
        "--ro-bind", Path(__file__).resolve(), "/tmp/check.py",
        "--ro-bind", args.binary.resolve(strict=True), "/tmp/candidate", *bind,
        "--clearenv", "--setenv", "PATH", "/usr/bin", "--setenv", "HOME", "/tmp/fixture",
        "--setenv", "XDG_RUNTIME_DIR", "/tmp/fixture", "--setenv", "PIPEWIRE_ALSA", "{ alsa.rate = 48000 }",
        "--setenv", "GIO_USE_VFS", "local",
        "dbus-run-session", "--", "python3", "-u", "-c",
        "import runpy,sys,os; runpy.run_path('/tmp/check.py')['exercise']("
        "sys.argv[1], int(sys.argv[2]), sys.argv[3:], os.path.exists('/tmp/reference'))",
        args.player, str(args.count), *(args.mode or ["no-device", "solo", "overlap", "short"]),
    ], check=True, timeout=20 + 70 * args.count)


if __name__ == "__main__":
    main()
