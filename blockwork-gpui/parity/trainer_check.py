#!/usr/bin/env python3
"""Check the saved outcome of a trainer.sh interaction scene."""
import json
from pathlib import Path
import sys

scene, config, project = sys.argv[1:]
if scene == "onboarding-finish":
    settings = json.loads((Path(config) / "settings.json").read_text())
    if settings.get("onboarding_done") is not True or settings.get("record_mouse_movement") is not True:
        sys.exit("Expected Get started and Record mouse movement to persist")
elif scene in ("trainer-review-approve", "trainer-menu-approve"):
    samples = [
        json.loads(path.read_text())
        for path in Path(project).glob("detector-samples/*/sample.json")
    ]
    negatives = [sample for sample in samples if sample["intended_negative"]]
    if len(negatives) != 1 or negatives[0]["review"] != "reviewed":
        sys.exit("Expected Enter to approve the queued negative example")
