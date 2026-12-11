#!/usr/bin/env python3
"""Writes detector projects for the trainer parity scenes into a config
folder. Usage: trainer_fixture.py <config-dir> <scene>; prints the project
to open, if any."""
import json
import os
import sys
import uuid

from PIL import Image, ImageDraw

root, scene = sys.argv[1], sys.argv[2]
projects = os.path.join(root, "Blockwork", "detector-projects")
os.makedirs(projects, exist_ok=True)
WIDTH, HEIGHT = 960, 540
# Fixed times, so both apps print the same dates.
EDITED = 1796000000


def frame(path, seed, sign):
    image = Image.new("RGB", (WIDTH, HEIGHT))
    draw = ImageDraw.Draw(image)
    for y in range(HEIGHT):
        shade = 40 + y * 60 // HEIGHT
        draw.line([(0, y), (WIDTH, y)], fill=(shade // 2, shade, shade + 30))
    draw.rectangle([0, 400, WIDTH, HEIGHT], fill=(70, 72, 60))
    for i in range(5):
        x = 60 + i * 180 + seed * 17
        draw.rectangle([x, 220, x + 90, 400], fill=(110 + i * 10, 100, 90))
    if sign:
        x, y, w, h = sign
        draw.rectangle([x, y, x + w, y + h], fill=(30, 160, 70), outline=(240, 240, 240), width=3)
    image.save(path)


def project(name, labels, samples, edited):
    folder = os.path.join(projects, name.lower().replace(" ", "-"))
    os.makedirs(os.path.join(folder, "detector-samples"), exist_ok=True)
    manifest = {"version": 1, "name": name, "labels": labels}
    for n, (review, negative, boxes) in enumerate(samples):
        ident = str(uuid.UUID(int=0x5EED0000 + n * 7919 + len(name)))
        directory = os.path.join(folder, "detector-samples", ident)
        os.makedirs(directory, exist_ok=True)
        sign = None if negative else (boxes[0]["x"], boxes[0]["y"], boxes[0]["width"], boxes[0]["height"]) if boxes else (600, 120, 140, 70)
        frame(os.path.join(directory, "frame.png"), n, sign)
        sample = {
            "id": ident,
            "session": {
                "id": "00000000-0000-4000-8000-000000000001",
                "armed_at": "2026-12-01T15:00:00Z",
                "window": {"id": "w1", "title": "Level 3", "app": "Game", "x": 0.0, "y": 0.0, "width": WIDTH, "height": HEIGHT},
            },
            "captured_at": f"2026-12-01T15:{10 + n:02}:00Z",
            "origin": [0.0, 0.0],
            "scale": 1.0,
            "width": WIDTH,
            "height": HEIGHT,
            "intended_negative": negative,
            "review": review,
            "boxes": boxes,
        }
        with open(os.path.join(directory, "sample.json"), "w") as f:
            json.dump(sample, f)
    path = os.path.join(folder, "detector-project.json")
    with open(path, "w") as f:
        json.dump(manifest, f)
    os.utime(path, (edited, edited))
    return folder


def box(x, y, w=140, h=70, label="exit sign"):
    return {"label": label, "x": x, "y": y, "width": w, "height": h}


labels = ["exit sign", "door"]
if scene == "trainer-projects":
    project("Exit signs", labels, [
        ("reviewed", False, [box(600, 120)]), ("queued", False, []), ("queued", True, []),
    ], EDITED)
    project("Doors", ["door"], [], EDITED - 86400)
elif scene == "trainer-review":
    print(project("Exit signs", labels, [
        ("queued", False, [box(600, 120), box(180, 260, 80, 120, "door")]),
        ("queued", False, []),
        ("queued", True, []),
        ("reviewed", False, [box(520, 140)]),
        ("discarded", False, []),
    ], EDITED))
elif scene == "trainer-approved":
    print(project("Exit signs", labels, [
        ("reviewed", False, [box(600, 120)]),
        ("reviewed", False, [box(420, 90)]),
        ("reviewed", True, []),
        ("reviewed", False, [box(300, 200, 160, 80)]),
    ], EDITED))
