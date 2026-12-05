#!/usr/bin/env python3
"""Recheck warm observations, outputs, source edits and summaries offline."""
import collections
import gzip
import hashlib
import json
import math
from pathlib import Path
import statistics

OUT = Path(__file__).resolve().parent


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def main():
    samples = [json.loads(line) for line in (OUT / "samples.jsonl").read_text().splitlines()]
    assert len(samples) == 146
    assert all(sample["status"] == 0 for sample in samples)
    meta = json.loads((OUT / "meta.json").read_text())
    assert digest(OUT / "run.py") == meta["harness_sha256"]
    assert digest(OUT / "original-driver.py") == meta["original_driver_sha256"]
    assert digest(OUT / "source.patch") == meta["source_patch_sha256"]
    assert (OUT / "struo.toml").read_text() == '[local_execution_state]\nenabled = true\nmax_size = "2GiB"\n'
    groups = collections.defaultdict(dict)
    scenarios = collections.defaultdict(lambda: collections.defaultdict(list))
    traces = []
    for sample in samples:
        scenario, round_, tool = sample["scenario"], sample["round"], sample["tool"]
        assert tool not in groups[scenario, round_]
        groups[scenario, round_][tool] = sample
        scenarios[scenario][tool].append(sample["seconds"])
        stem = OUT / "raw" / f"{scenario}-{round_}-{tool}"
        assert json.loads(stem.with_suffix(".json").read_text()) == sample
        assert Path(sample["argv"][3]).name == ("cargo" if tool == "cargo" else "struo-metadata-frontier")
        if tool == "cargo":
            assert "--offline" in sample["argv"]
            assert sample["argv"][sample["argv"].index("--target-dir") + 1] == "/home/user/helix-benchmark-state/native-isolated"
        else:
            rows = [json.loads(line) for line in gzip.open(stem.with_suffix(".log.gz"), "rt")]
            counts = collections.Counter(row["fields"].get("message") for row in rows)
            assert counts["session started"] == counts["session finished"] == 1
            assert not any(row["fields"].get("success") is False for row in rows
                           if row["fields"].get("message") == "session finished")
            caches = collections.Counter(row["fields"]["cache"] for row in rows
                                         if row["fields"].get("message") == "completed cacheable declared graph action")
            if scenario == "prime":
                assert counts["expanded deferred graph"] == 21 and caches == {"hit": 845}
            elif scenario == "unchanged":
                assert counts["reused unchanged build receipt"] == 1
                assert counts["expanded deferred graph"] == counts["spawning local command"] == 0
            else:
                assert counts["reused the settled graph"] == 1 and counts["expanded deferred graph"] == 0
                commands = {"leaf": 4, "leaf-revert": 4, "core": 2, "core-revert": 2,
                            "semantic-change": 3, "semantic-revert": 0}[scenario]
                assert counts["spawning local command"] == commands and caches["miss"] == commands
            traces.append(dict(scenario=scenario, round=round_,
                               receipt=counts["reused unchanged build receipt"],
                               settled=counts["reused the settled graph"],
                               expansions=counts["expanded deferred graph"],
                               commands=counts["spawning local command"], cache=dict(caches)))
    expected = {"prime": 1, "unchanged": 20, "leaf": 20, "leaf-revert": 1,
                "core": 20, "core-revert": 1, "semantic-change": 5, "semantic-revert": 5}
    assert set(scenarios) == set(expected)
    assert len(groups) == 73
    paired = collections.defaultdict(list)
    for (scenario, round_), group in groups.items():
        assert set(group) == {"cargo", "struo"}
        assert [tool for tool in sorted(group, key=lambda tool: group[tool]["order"])] == (
            ["cargo", "struo"] if round_ % 2 else ["struo", "cargo"])
        paired[scenario].append(group["struo"]["seconds"] / group["cargo"]["seconds"])
        for flag in ("version", "help"):
            outputs = [(OUT / "raw" / f"{scenario}-{round_}-{tool}.{flag}").read_bytes()
                       for tool in ("cargo", "struo")]
            assert outputs[0] == outputs[1]
            if flag == "version":
                prefix = f"helix-probe-metadata-frontier-warm-{round_} " if scenario == "semantic-change" else "helix "
                assert outputs[0].startswith(prefix.encode())
        if scenario in ("leaf", "core", "semantic-change"):
            patch = (OUT / "raw" / f"{scenario}-{round_}.patch").read_text()
            if scenario in ("leaf", "core"):
                for edit in range(1, round_ + 1):
                    assert f"+// metadata-frontier-warm-20261204-{scenario}-novel-{edit}\n" in patch
                assert f"-novel-{round_ + 1}\n" not in patch
            else:
                assert f"helix-probe-metadata-frontier-warm-{round_}" in patch
    summary = json.loads((OUT / "summary.json").read_text())
    assert set(summary) == set(expected)
    for scenario, tools in scenarios.items():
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
    result = dict(successful_builds=146, matching_output_pairs=73, semantic_changes_and_reverts=5,
                  recomputed_summaries=True, traces=traces,
                  wins={scenario: sum(ratio < 1 for ratio in ratios) for scenario, ratios in paired.items()})
    (OUT / "check.json").write_text(json.dumps(result, indent=2) + "\n")
    print("PASS: 146 builds, 73 output pairs, five semantic changes/reverts, all summaries and 73 session logs")


if __name__ == "__main__":
    main()
