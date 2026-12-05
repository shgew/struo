#!/usr/bin/env python3
"""Verify the retained warm-local observations without the build fixture."""
import collections
import gzip
import hashlib
import json
import math
from pathlib import Path
import statistics
import sys

ROOT = Path(__file__).resolve().parent
OUT = ROOT / sys.argv[1]


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def main():
    samples = [json.loads(line) for line in (OUT / "samples.jsonl").read_text().splitlines()]
    assert len(samples) == 146 and all(row["status"] == 0 for row in samples)
    meta = json.loads((OUT / "meta.json").read_text())
    pins = json.loads((ROOT / "pins.json").read_text())
    assert meta["binary_sha256"] == pins["candidate" if OUT.name.startswith("candidate") else "baseline"]
    assert digest(ROOT / "run.py") == meta["harness_sha256"]
    if "launcher_file" in meta:
        assert digest(ROOT / meta["launcher_file"]) == meta["launcher_sha256"]
    assert digest(ROOT / "original-driver.py") == meta["original_driver_sha256"]
    assert digest(OUT / "source.patch") == meta["source_patch_sha256"]
    groups, populations, traces = collections.defaultdict(dict), collections.defaultdict(lambda: collections.defaultdict(list)), []
    for sample in samples:
        scenario, round_, tool = sample["scenario"], sample["round"], sample["tool"]
        assert tool not in groups[scenario, round_]
        groups[scenario, round_][tool] = sample
        populations[scenario][tool].append(sample["seconds"])
        stem = OUT / "raw" / f"{scenario}-{round_}-{tool}"
        assert json.loads(stem.with_suffix(".json").read_text()) == sample
        assert sample["argv"] == meta["native_argv" if tool == "cargo" else "struo_argv"]
        if tool == "struo":
            rows = [json.loads(line) for line in gzip.open(stem.with_suffix(".log.gz"), "rt")]
            counts = collections.Counter(row["fields"].get("message") for row in rows)
            assert counts["session started"] == counts["session finished"] == 1
            assert all(row["fields"].get("changed_environment", "[]") == "[]" for row in rows)
            traces.append(dict(scenario=scenario, round=round_,
                               receipt=counts["reused unchanged build receipt"],
                               derived=counts["reused the derived graph"],
                               settled=counts["reused the settled graph"],
                               expansions=counts["expanded deferred graph"],
                               commands=counts["spawning local command"]))
    expected = {"prime": 1, "unchanged": 20, "leaf": 20, "core": 20,
                "leaf-revert": 1, "core-revert": 1, "semantic-change": 5, "semantic-revert": 5}
    assert set(populations) == set(expected) and len(groups) == 73
    paired = collections.defaultdict(list)
    for (scenario, round_), group in groups.items():
        assert set(group) == {"cargo", "struo"}
        assert [tool for tool in sorted(group, key=lambda tool: group[tool]["order"])] == (
            ["cargo", "struo"] if round_ % 2 else ["struo", "cargo"])
        paired[scenario].append(group["struo"]["seconds"] / group["cargo"]["seconds"])
        for flag in ["version", "help"]:
            outputs = [(OUT / "raw" / f"{scenario}-{round_}-{tool}.{flag}").read_bytes() for tool in ["cargo", "struo"]]
            assert outputs[0] == outputs[1]
            if flag == "version":
                prefix = f"helix-probe-{meta['edit_prefix']}-{round_} " if scenario == "semantic-change" else "helix "
                assert outputs[0].startswith(prefix.encode())
        if scenario in ["leaf", "core", "semantic-change"]:
            patch = (OUT / "raw" / f"{scenario}-{round_}.patch").read_text()
            if scenario == "semantic-change":
                assert f"helix-probe-{meta['edit_prefix']}-{round_}" in patch
            else:
                assert all(f"+// {meta['edit_prefix']}-{scenario}-novel-{i}\n" in patch for i in range(1, round_ + 1))
                assert f"-novel-{round_ + 1}\n" not in patch
    summary = json.loads((OUT / "summary.json").read_text())
    for scenario, tools in populations.items():
        assert all(len(values) == expected[scenario] for values in tools.values())
        for tool, values in tools.items():
            actual = summary[scenario][tool]
            independent = dict(n=len(values), median=statistics.median(values), minimum=min(values), maximum=max(values))
            if len(values) >= 20:
                independent["exploratory_nearest_rank_p95"] = sorted(values)[math.ceil(.95 * len(values)) - 1]
            assert actual == independent
        assert summary[scenario]["ratio_of_medians"] == statistics.median(tools["struo"]) / statistics.median(tools["cargo"])
        assert summary[scenario]["median_paired_ratio"] == statistics.median(paired[scenario])
    validation = json.loads((OUT / "validation.json").read_text())
    assert validation["observations"] == 146 and validation["source_and_binary_hashes_unchanged"]
    result = dict(builds=146, matching_pairs=73, semantic_changes=5, semantic_reverts=5,
                  wins={scenario: sum(ratio < 1 for ratio in ratios) for scenario, ratios in paired.items()},
                  traces=traces)
    (OUT / "check.json").write_text(json.dumps(result, indent=2) + "\n")
    print(f"PASS {OUT.name}: 146 builds, 73 matching output pairs, five semantic changes/reverts, summaries and session logs")
    print("Non-prime expansion observations:", [row for row in traces if row["scenario"] != "prime" and row["expansions"]])


if __name__ == "__main__":
    main()
