"""Check for the accent outline itself. A whole-window score misses a single unlit row."""

from pathlib import Path
import sys

import numpy as np
from PIL import Image


def outline(path, rect):
    with Image.open(path) as image:
        r, g, b = np.array(image.crop(rect).convert("RGB"), dtype=np.int16).transpose(2, 0, 1)
        return int(np.count_nonzero((b - r > 75) & (b - g > 28)))


def check(folder):
    # The 1600 x 1100 English rail layout in editor.sh. Exclude the scrollbar.
    for name, rect in [("run", (250, 268, 367, 332)), ("tray", (250, 334, 505, 399))]:
        counts = {
            pose: outline(folder / f"{pose}.png", rect)
            for pose in ("rest", "run", "tray", "leave")
        }
        # Icons stay blue. Only the hovered row gains a long blue edge.
        resting = counts.pop("rest")
        active = counts.pop(name)
        if active < resting + 100 or any(abs(n - resting) > 25 for n in counts.values()):
            raise SystemExit(
                f"Wrong {name} highlight in {folder} "
                f"(blue pixels {resting} at rest, {active} active, {counts})"
            )


def check_preview(folder):
    # After a 120 px resize, the palette ends at x=400. The tail of
    # WHEN TRAY ITEM should extend over the grid only while hovered.
    rest = folder / "narrow.png"
    with Image.open(rest) as image:
        if image.crop((412, 224, 480, 249)).getcolors(1) is not None:
            raise SystemExit(f"Palette did not narrow in {folder}")
    tail = (412, 334, 690, 399)
    resting = outline(rest, tail)
    active = outline(folder / "reveal.png", tail)
    away = outline(folder / "away.png", tail)
    if active < resting + 120 or abs(away - resting) > 20:
        raise SystemExit(f"Clipped block did not reveal its end and clear it in {folder}")


if __name__ == "__main__":
    for arg in sys.argv[1:]:
        folder = Path(arg)
        check(folder)
        if folder.name.startswith("gpui-"):
            check_preview(folder)
