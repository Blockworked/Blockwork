#!/usr/bin/env python3
"""Helpers for overlays.sh.

  overlays.py qt <countdown|active> <scheme> <out.png>
                                     the Qt recording overlay through
                                     blockwork-qt's QML test runner; writes
                                     <out>.json with the card's box
  overlays.py compare <qt.png> <gpui.png> <out-prefix>
                                     finds the Qt card in the GPUI capture and
                                     compares the two with compare.py
"""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import numpy as np
from PIL import Image

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent / "pages"))
from pages import compare_py, fonts_conf, root  # noqa: E402


def qt(phase, scheme, out):
    out = Path(out).resolve()
    config = {"phase": phase, "scheme": scheme, "out": str(out)}
    with tempfile.TemporaryDirectory(prefix="bwo-qt-") as temporary:
        test = (here / "tst_overlay.qml.in").read_text().replace("/*CONFIG*/", json.dumps(config))
        (Path(temporary) / "tst_overlay.qml").write_text(test)
        home = Path(temporary) / "home"
        (home / ".config").mkdir(parents=True)
        (home / ".config/kdeglobals").write_text(
            "[General]\nfont=Atkinson Hyperlegible Next,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1\n")
        env = {**os.environ, "BLOCKWORK_QML_TESTS": temporary, "BLOCKWORK_ANY_BLOCKSTITCH": "1",
               "FONTCONFIG_FILE": str(fonts_conf(temporary)), "LANG": "en_US.UTF-8", "HOME": str(home),
               "XDG_CONFIG_HOME": str(home / ".config"), "QT_QPA_PLATFORMTHEME": "kde"}
        result = subprocess.run([sys.executable, str(root / "blockwork-qt/tests/run.py")],
                                env=env, capture_output=True, text=True)
    log = result.stdout + result.stderr
    found = re.search(r"PARITY_RECT (\{.*?\})", log)
    if result.returncode or not found or not out.is_file():
        sys.exit(f"Qt capture of the {phase} overlay failed:\n{log[-4000:]}")
    Path(str(out) + ".json").write_text(found.group(1))


def locate(image, template):
    """Top-left of `template` in `image`, by FFT cross-correlation of edges."""
    def edges(a):
        g = a.mean(axis=2)
        return np.abs(np.diff(g, axis=0))[:, :-1] + np.abs(np.diff(g, axis=1))[:-1, :]
    i, t = edges(image), edges(template)
    t = t - t.mean()
    shape = (i.shape[0] + t.shape[0], i.shape[1] + t.shape[1])
    score = np.fft.irfft2(np.fft.rfft2(i, shape) * np.conj(np.fft.rfft2(t, shape)), shape)
    score = score[: i.shape[0] - t.shape[0], : i.shape[1] - t.shape[1]]
    y, x = np.unravel_index(np.argmax(score), score.shape)
    return int(x), int(y)


def compare(qt_png, gpui_png, prefix):
    box = json.loads(Path(qt_png + ".json").read_text())
    a = np.asarray(Image.open(qt_png).convert("RGB")).astype(np.int16)
    b = np.asarray(Image.open(gpui_png).convert("RGB")).astype(np.int16)
    crop_a = a[box["y"]:box["y"] + box["h"], box["x"]:box["x"] + box["w"]]
    x, y = locate(b, crop_a)
    best = None
    for dy in range(-2, 3):
        for dx in range(-2, 3):
            crop_b = b[y + dy:y + dy + crop_a.shape[0], x + dx:x + dx + crop_a.shape[1]]
            if crop_b.shape != crop_a.shape:
                continue
            err = float(np.abs(crop_a - crop_b).mean())
            if best is None or err < best[0]:
                best = (err, crop_b)
    if best is None:
        sys.exit("the GPUI capture is smaller than the Qt card")
    Image.fromarray(crop_a.astype(np.uint8)).save(prefix + "-qt.png")
    Image.fromarray(best[1].astype(np.uint8)).save(prefix + "-gpui.png")
    print(subprocess.check_output(
        [sys.executable, str(compare_py), prefix + "-qt.png", prefix + "-gpui.png", prefix], text=True).strip())


if __name__ == "__main__":
    command, args = sys.argv[1], sys.argv[2:]
    if command == "qt":
        qt(*args)
    elif command == "compare":
        compare(*args)
    else:
        sys.exit(__doc__)
