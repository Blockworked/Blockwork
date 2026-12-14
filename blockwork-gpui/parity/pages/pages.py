#!/usr/bin/env python3
"""Helpers for dialogs.sh.

  pages.py apps <out.json>                  the installed-apps fixture
  pages.py qt <page> <scheme> <out.png> <width> <height>
                                            the Qt capture, through blockwork-qt's
                                            QML test runner; writes <out>.json
                                            with the dialog's box
  pages.py compare <qt.png> <gpui.png> <out-prefix>
                                            crops both to the Qt dialog's box and
                                            compares them with compare.py
"""
import base64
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
root = here.parents[2]
compare_py = Path(os.environ.get("PARITY_COMPARE", root.parent / "blockstitch/tests/parity/compare.py"))
# Tuple variants' one field, as the daemon names it on the wire.
TUPLE_FIELDS = {"WhenCron": "expression"}


def apps():
    icon = base64.b64encode((root / "res/icons/blockwork.png").read_bytes()).decode()
    entry = lambda name, command, icon=None: {
        "name": name, "command": command, "icon": icon, "window": name, "process": command}
    return [
        entry("Blockwork", "blockwork", "data:image/png;base64," + icon),
        entry("Calculator", "gnome-calculator"),
        entry("Code", "code"),
        entry("Files", "nautilus"),
        entry("Firefox Web Browser", "firefox"),
        entry("Krita", "krita", "data:image/png;base64," + icon),
        entry("Terminal", "konsole"),
        entry("Text Editor", "kate"),
    ]


def languages():
    """The language details the GPUI build compiled in, as the Qt translator gives them."""
    found = sorted((root / "target").glob("*/build/blockwork-client/*/out/languages.json"),
                   key=lambda p: p.stat().st_mtime)
    if not found:
        sys.exit("no compiled languages.json: build blockwork-gpui first")
    return json.loads(found[-1].read_text())


def wire(instruction):
    """A stored instruction as the state sends it."""
    out = {"id": instruction["id"]}
    kind = instruction["kind"]
    if isinstance(kind, str):
        out["type"] = kind
    else:
        (name, fields), = kind.items()
        out["type"] = name
        if name in TUPLE_FIELDS:
            out[TUPLE_FIELDS[name]] = fields
        else:
            out.update(fields)
    return out


def state(scheme):
    record = json.loads((here / "macro.json").read_text())
    for strand in record["strands"]:
        strand["instructions"] = [wire(i) for i in strand["instructions"]]
    return {
        "current_macro": record, "recording_phase": {"phase": "Idle", "countdown": None},
        "key_capture": None, "can_undo": False, "can_redo": False, "record_mouse_movement": False,
        "record_mouse_relative": False, "absolute_mouse_position_available": True, "globals": [],
        "language": "en", "color_scheme": scheme, "clock_format": "24h", "palette_layout": "rail",
        "animation_speed": 0, "library": [{"id": record["id"], "name": record["name"], "folder": ""}],
    }


def fonts_conf(directory):
    """Points fontconfig's sans-serif at Blockwork's bundled font, as the app loads it."""
    conf = Path(directory) / "fonts.conf"
    conf.write_text(f"""<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
  <include ignore_missing="yes">/etc/fonts/fonts.conf</include>
  <dir>{root / "res/fonts"}</dir>
  <alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias>
  <alias binding="strong"><family>Sans Serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias>
</fontconfig>
""")
    return conf


def qt(page, scheme, out, width, height):
    out = Path(out).resolve()
    page, _, value = page.partition(":")
    config = {"page": page, "value": value, "scheme": scheme, "out": str(out),
              "width": int(width), "height": int(height),
              "state": state(scheme), "apps": apps(),
              "languages": languages() if page == "language" else [],
              "devices": json.loads((here.parent / "fixtures/devices.json").read_text())}
    with tempfile.TemporaryDirectory(prefix="bwp-qt-") as temporary:
        test = (here / "tst_page.qml.in").read_text().replace("/*CONFIG*/", json.dumps(config))
        (Path(temporary) / "tst_page.qml").write_text(test)
        # The app's default font as Plasma gives it: Atkinson at 10 pt.
        home = Path(temporary) / "home"
        (home / ".config").mkdir(parents=True)
        (home / ".config/kdeglobals").write_text(
            "[General]\nfont=Atkinson Hyperlegible Next,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1\n")
        runtime = Path(temporary) / "runtime"
        runtime.mkdir(mode=0o700)
        env = {**os.environ, "BLOCKWORK_QML_TESTS": temporary,
               "FONTCONFIG_FILE": str(fonts_conf(temporary)), "LANG": "en_US.UTF-8", "HOME": str(home),
               "XDG_CONFIG_HOME": str(home / ".config"), "XDG_RUNTIME_DIR": str(runtime),
               "XDG_DATA_HOME": str(home / ".local/share"), "XDG_STATE_HOME": str(home / ".local/state"),
               "XDG_CACHE_HOME": str(home / ".cache"), "QT_QPA_PLATFORMTHEME": "kde"}
        for key in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"):
            env.pop(key, None)
        result = subprocess.run(["dbus-run-session", "--", sys.executable,
                                 str(root / "blockwork-qt/tests/run.py")],
                                env=env, capture_output=True, text=True)
    log = result.stdout + result.stderr
    found = re.search(r"PARITY_RECT (\{.*?\})", log)
    if result.returncode or not found or not out.is_file():
        sys.exit(f"Qt capture of {page} failed:\n{log[-4000:]}")
    Path(str(out) + ".json").write_text(found.group(1))


def compare(qt_png, gpui_png, prefix):
    box = json.loads(Path(qt_png + ".json").read_text())
    a = np.asarray(Image.open(qt_png).convert("RGB")).astype(np.int16)
    b = np.asarray(Image.open(gpui_png).convert("RGB")).astype(np.int16)
    # The GPUI capture has the frame's shadow around the same-sized page.
    ox, oy = (b.shape[1] - a.shape[1]) // 2, (b.shape[0] - a.shape[0]) // 2
    pad = 4
    x0, y0 = max(0, box["x"] - pad), max(0, box["y"] - pad)
    x1, y1 = min(a.shape[1], box["x"] + box["w"] + pad), min(a.shape[0], box["y"] + box["h"] + pad)
    crop_a = a[y0:y1, x0:x1]
    # Allow a pixel or two of rounding in where each toolkit centres the dialog.
    best = None
    for dy in range(-3, 4):
        for dx in range(-3, 4):
            ys, xs = y0 + oy + dy, x0 + ox + dx
            crop_b = b[ys:ys + crop_a.shape[0], xs:xs + crop_a.shape[1]]
            if crop_b.shape != crop_a.shape:
                continue
            err = float(np.abs(crop_a - crop_b).mean())
            if best is None or err < best[0]:
                best = (err, dx, dy, crop_b)
    if best is None:
        sys.exit("the GPUI capture is smaller than the Qt dialog")
    Image.fromarray(crop_a.astype(np.uint8)).save(prefix + "-qt.png")
    Image.fromarray(best[3].astype(np.uint8)).save(prefix + "-gpui.png")
    metrics = json.loads(subprocess.check_output(
        [sys.executable, str(compare_py), prefix + "-qt.png", prefix + "-gpui.png", prefix], text=True))
    metrics["shift"] = [best[1], best[2]]
    print(json.dumps(metrics))


if __name__ == "__main__":
    command, args = sys.argv[1], sys.argv[2:]
    if command == "apps":
        Path(args[0]).write_text(json.dumps(apps()))
    elif command == "qt":
        qt(*args)
    elif command == "compare":
        compare(*args)
    else:
        sys.exit(__doc__)
