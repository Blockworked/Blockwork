#!/usr/bin/env python3
"""Summarize timestamped continuous visual fixture reports."""

import argparse
import collections
import json
import math
import pathlib


def distribution(values):
    ordered = sorted(values)
    if not ordered:
        return None

    def nearest_rank(fraction):
        return round(ordered[math.ceil(len(ordered) * fraction) - 1] / 1000, 3)

    return {
        "n": len(ordered),
        "p50_ms": nearest_rank(0.5),
        "p95_ms": nearest_rank(0.95),
        "max_ms": nearest_rank(1),
    }


def collect(report, stats):
    scene = report["scene"]
    renders = {frame["id"]: frame for frame in scene["renderer"]}
    cue = next((frame for frame in renders.values() if frame["cue"]), None)
    response = next((event for event in scene["input"] if event["axes"]["camera"] == -23000), None)
    effect = scene["first_effect_us"]
    if cue and response:
        stats["cue_to_input_from_x11_ack"].append(response["kernel_us"] - cue["committed_us"])
        stats["cue_to_input_from_x11_submit"].append(response["kernel_us"] - cue["submit_us"])
        stats["cue_publication_bracket"].append(cue["committed_us"] - cue["submit_us"])
    if response and effect:
        stats["input_to_renderer_effect"].append(effect - response["kernel_us"])
    for sample in report["observations"]:
        stats["capture"].append(sample["capture_finished_us"] - sample["capture_started_us"])
        stats["capture_queue_age"].append(sample["detector_started_us"] - sample["capture_finished_us"])
        stats["observation_age_at_decision"].append(sample["decision_us"] - sample["captured_us"])
        stats["detector"].append(sample["detector_ms"] * 1000)
        if render := renders.get(sample["render_id"]):
            stats["x11_ack_to_decision"].append(sample["decision_us"] - render["committed_us"])
    for output in report["output"]:
        stats["write_ack"].append(output["acknowledged_us"] - output["request_us"])
        if output["scheduled_us"] is not None:
            stats["output_tick_lateness"].append(output["request_us"] - output["scheduled_us"])
    writes_by_axes = collections.defaultdict(list)
    for output in report["output"]:
        axes = output["axes"]
        writes_by_axes[axes["forward"], axes["camera"]].append(output)
    for event in scene["input"]:
        axes = event["axes"]
        if output := next((output for output in writes_by_axes[axes["forward"], axes["camera"]]
                           if output["request_us"] <= event["kernel_us"] <= output["acknowledged_us"]), None):
            stats["changed_write_to_kernel"].append(event["kernel_us"] - output["request_us"])
    neutral = scene["input"][-1] if scene["input"] else None
    if neutral and not any(neutral["axes"].values()):
        if report["fault_us"] is not None:
            stats["fault_to_kernel_neutral"].append(neutral["kernel_us"] - report["fault_us"])
        else:
            stats["stop_to_kernel_neutral"].append(neutral["kernel_us"] - report["stop_requested_us"])
    if report["neutral_acknowledged_us"] is not None:
        stats["stop_to_lease_ack"].append(report["neutral_acknowledged_us"] - report["stop_requested_us"])
    stats["driver_process_cpu"].append(report["driver_process_cpu_us"])
    stats["instant_anchor_uncertainty"].append(report["clock_uncertainty_us"])


def summarize(reports):
    groups = collections.defaultdict(list)
    for report in reports:
        key = tuple(report[name] for name in ("capture_interval_ms", "observer_count", "output_hz", "scenario"))
        groups[key].append(report)
    for (interval, load, hz, scenario), group in groups.items():
        stats = collections.defaultdict(list)
        for report in group:
            collect(report, stats)
        yield {
            "capture_interval_ms": interval,
            "concurrent_observers": load,
            "output_hz": hz,
            "scenario": scenario,
            "runs": len(group),
            "passed": sum(report["passed"] for report in group),
            "dropped_capture_sequences": sum(report["dropped_capture_sequences"] for report in group),
            "repeated_render_samples": sum(
                first["render_id"] == second["render_id"]
                for report in group
                for first, second in zip(report["observations"], report["observations"][1:])
            ),
            "skipped_output_ticks": sum(report["skipped_output_ticks"] for report in group),
            "observation_loop_errors": sum(len(report["errors"]) for report in group),
            "timing": {name: distribution(values) for name, values in stats.items()},
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", type=pathlib.Path, nargs="+")
    args = parser.parse_args()
    reports = (json.loads(path.read_text()) for path in args.reports)
    print(json.dumps(list(summarize(reports)), indent=2))


if __name__ == "__main__":
    main()
