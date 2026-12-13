#!/usr/bin/env python3
"""Summarize a run directory: medians, ranges, ratios to Cargo, and proxy traffic.

usage: summarize.py RUN_DIR   (writes RUN_DIR/summary.json and prints a table)
"""
import json
import statistics
import sys
from pathlib import Path

run = Path(sys.argv[1])
samples = [
    json.loads(line)
    for line in (run / "samples.jsonl").read_text().splitlines()
    if line.strip()
]
tool_order = [
    "cargo",
    "cargo-ci",
    "sccache",
    "bazel",
    "buck2",
    "subrosa",
    "subrosa-ci",
    "struo",
    "struo-stateful",
]
present_tools = [t for t in tool_order if any(s["tool"] == t for s in samples)]
scenarios = [
    "cold",
    "remote",
    "remote-leaf",
    "worktree-fresh",
    "worktree-leaf",
    "incremental-leaf",
    "incremental-core",
]
cells = {}
for scenario in scenarios:
    for tool in present_tools:
        matching = [
            s
            for s in samples
            if s["scenario"] == scenario and s["tool"] == tool and s["exit"] == 0
        ]
        if not matching:
            continue
        values = sorted(s["seconds"] for s in matching)
        entry = {
            "n": len(values),
            "median": round(statistics.median(values), 3),
            "min": values[0],
            "max": values[-1],
            "samples": values,
        }
        if all("proxy_down_bytes" in s for s in matching):
            entry["proxy_down_bytes_median"] = int(
                statistics.median(s["proxy_down_bytes"] for s in matching)
            )
            entry["proxy_up_bytes_median"] = int(
                statistics.median(s["proxy_up_bytes"] for s in matching)
            )
            entry["proxy_connections_median"] = int(
                statistics.median(s["proxy_connections"] for s in matching)
            )
        cells.setdefault(scenario, {})[tool] = entry

# Cargo has no remote cache; its remote-scenario reference is its own cold build.
summary = {
    "cells": cells,
    "ratio_method": (
        "tool median / Cargo median for the same scenario; "
        "remote compares against Cargo's cold median (and cargo-ci cold median in vs_cargo_ci)"
    ),
}
for scenario, row in cells.items():
    ref_cargo = (cells.get("cold", {}) if scenario == "remote" else row).get("cargo")
    ref_cargo_ci = (
        cells.get("cold", {}) if scenario in ("remote", "incremental-leaf", "incremental-core") else row
    ).get("cargo-ci")
    for cell in row.values():
        if ref_cargo:
            cell["vs_cargo"] = round(cell["median"] / ref_cargo["median"], 3)
        if ref_cargo_ci and scenario in ("cold", "remote", "remote-leaf"):
            cell["vs_cargo_ci"] = round(cell["median"] / ref_cargo_ci["median"], 3)

validation = [
    json.loads(line)
    for line in (run / "validation.jsonl").read_text().splitlines()
    if line.strip()
]
summary["validation"] = {
    "builds_checked": len(validation),
    "parse_outputs": sorted({v["parse_sha256"] for v in validation}),
    "versions": sorted({v["version"] for v in validation}),
    "parse_failures": sum(1 for v in validation if v["parse_exit"]),
}
summary["remote_seed_seconds"] = {
    s["tool"]: s["seconds"] for s in samples if s["scenario"] == "remote-seed"
}
summary["remote_seed_proxy_up_bytes"] = {
    s["tool"]: s["proxy_up_bytes"]
    for s in samples
    if s["scenario"] == "remote-seed" and "proxy_up_bytes" in s
}
summary["worktree_seed_seconds"] = {
    s["tool"]: s["seconds"] for s in samples if s["scenario"] == "worktree-seed"
}
summary["incremental_initial_seconds"] = {
    s["tool"]: s["seconds"] for s in samples if s["scenario"] == "incremental-initial"
}
(run / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")

print(f"{'scenario':18}" + "".join(f"{t:>16}" for t in present_tools))
for scenario in scenarios:
    row = cells.get(scenario, {})
    line = f"{scenario:18}"
    for tool in present_tools:
        cell = row.get(tool)
        text = f"{cell['median']:.2f}s n={cell['n']}" if cell else "-"
        line += f"{text:>16}"
    print(line)
print(json.dumps(summary["validation"], indent=2))
