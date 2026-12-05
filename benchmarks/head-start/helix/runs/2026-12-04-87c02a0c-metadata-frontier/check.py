#!/usr/bin/env python3
"""Recheck every retained observation without executing a build."""
import collections
import gzip
import hashlib
import json
from pathlib import Path
import statistics

OUT = Path(__file__).resolve().parent


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def main():
    samples = json.loads((OUT / "artifact-checks.json").read_text())
    assert len(samples) == 51
    assert all(row["status"] == 0 for row in samples)
    meta = json.loads((OUT / "meta.json").read_text())
    assert digest(OUT / "original-driver.py") == meta["original_driver_sha256"]
    assert digest(OUT / "baseline.patch") == meta["baseline_patch_sha256"]
    assert digest(OUT / "source.patch") == meta["source_patch_sha256"]
    assert all(digest(OUT / name) == sha for name, sha in meta["harness_sha256"].items())
    groups = collections.defaultdict(list)
    actions = []
    for row in samples:
        scenario, round_, variant = row["scenario"], row["round"], row["variant"]
        groups[scenario, round_].append(row)
        stem = OUT / "raw" / f"{scenario}-{round_}-{variant}"
        if variant != "cargo":
            assert Path(row["argv"][3]).name == {
                "baseline": "struo-selected-lowering", "candidate": "struo-metadata-frontier"}[variant]
            counts = collections.Counter()
            paths = collections.Counter()
            for line in gzip.open(stem.with_suffix(".log.gz"), "rt"):
                fields = json.loads(line)["fields"]
                message = fields.get("message")
                if message == "completed cacheable declared graph action":
                    counts[fields["cache"]] += 1
                elif message == "expanded deferred graph":
                    counts["expansions"] += 1
                elif message == "materializing fresh directory snapshot privately":
                    counts["materializations"] += 1
                    paths[fields["path"]] += 1
                elif message == "spawning local command":
                    counts["commands"] += 1
            assert counts["hit"] + counts["miss"] == 845, counts
            expected = {"fresh": (845, 0), "leaf": (841, 4), "core": (837, 8),
                        "semantic": (842, 3), "revert": (845, 0)}[scenario]
            assert (counts["hit"], counts["miss"]) == expected, (row, counts)
            assert counts["expansions"] == (110 if variant == "baseline" else 21), counts
            assert counts["commands"] == expected[1], counts
            assert max(paths.values()) == 1, paths
            if scenario == "fresh":
                assert len(paths) == 548, paths
            actions.append(dict(scenario=scenario, round=round_, variant=variant,
                                unique_materialized_paths=len(paths),
                                max_materializations_per_path=max(paths.values()), **counts))
    assert len(groups) == 17
    for (scenario, round_), rows in groups.items():
        assert {row["variant"] for row in rows} == {"cargo", "baseline", "candidate"}
        for flag in ("version", "help"):
            outputs = [(OUT / "raw" / f"{scenario}-{round_}-{row['variant']}.{flag}").read_bytes()
                       for row in rows]
            assert outputs[0] == outputs[1] == outputs[2]
            if flag == "version":
                assert outputs[0].startswith(b"helix-cache-probe " if scenario == "semantic" else b"helix ")
    summary = json.loads((OUT / "summary.json").read_text())
    paired = {}
    for variant, scenarios in summary.items():
        for scenario, actual in scenarios.items():
            values = [r["seconds"] for r in samples if r["variant"] == variant and r["scenario"] == scenario]
            assert actual == dict(n=len(values), median=statistics.median(values),
                                  minimum=min(values), maximum=max(values))
            assert len(values) == (1 if scenario in ("semantic", "revert") else 5)
            if variant == "candidate" and len(values) == 5:
                paired[scenario] = {}
                for control in ("cargo", "baseline"):
                    ratios = []
                    for round_ in range(1, 6):
                        group = {r["variant"]: r["seconds"] for r in groups[scenario, round_]}
                        ratios.append(group["candidate"] / group[control])
                    paired[scenario][control] = dict(ratios=ratios, median=statistics.median(ratios))
    assert json.loads((OUT / "validation.json").read_text())["seed_unchanged"]
    result = dict(successful_builds=51, matching_output_triplets=17,
                  semantic_change_and_revert=True, summary_recomputed=True,
                  actions=actions, paired_ratios=paired)
    (OUT / "check.json").write_text(json.dumps(result, indent=2) + "\n")
    print("PASS: 51 builds, 17 output triplets, semantic change/revert, action counts and summaries")


if __name__ == "__main__":
    main()
