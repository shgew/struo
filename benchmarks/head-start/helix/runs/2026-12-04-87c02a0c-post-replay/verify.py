"""Offline evidence checks; --live additionally checks retained executables/sources."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--live", action="store_true")
    args = parser.parse_args()
    pins = json.loads((ROOT / "pins.json").read_text())
    inventories = []
    for phase in ["before", "candidate-rerun", "after"]:
        subprocess.run([sys.executable, str(ROOT / "check.py"), phase], check=True)
        check = json.loads((ROOT / phase / "check.json").read_text())
        for row in check["traces"]:
            if row["scenario"] == "unchanged":
                assert row["receipt"] == 1 and row["commands"] == 0
            elif row["scenario"] in ["leaf", "core"]:
                assert row["derived"] == row["settled"] == 1
                assert row["expansions"] == 0
                assert row["commands"] == (4 if row["scenario"] == "leaf" else 2)
        inventories.append(json.loads((ROOT / phase / "graph-inventory.json").read_text()))
    for name in inventories[0]:
        for field in ["canonical_graph_sha256", "targets", "schema"]:
            assert len({inventory[name][field] for inventory in inventories}) == 1
    prefix = (ROOT / "after-interruption.jsonl").read_text().splitlines()
    final = (ROOT / "after/samples.jsonl").read_text().splitlines()
    assert len(prefix) == 139 and final[:139] == prefix
    assert "Disk safety stop:" in (ROOT / "after.log").read_text()
    continuation = json.loads((ROOT / "after/validation.json").read_text())
    assert continuation["continuation_sha256"] == digest(ROOT / "finish.py")
    partial = ROOT / "candidate"
    rows = [json.loads(line) for line in (partial / "samples.jsonl").read_text().splitlines()]
    assert len(rows) == 76 and all(row["status"] == 0 for row in rows)
    assert {(row["scenario"], row["round"]) for row in rows} == (
        {("prime", 1)} | {("unchanged", i) for i in range(1, 21)} | {("leaf", i) for i in range(1, 18)})
    assert "Disk safety stop:" in (ROOT / "candidate.log").read_text()
    meta = json.loads((partial / "meta.json").read_text())
    assert meta["binary_sha256"] == pins["candidate"]
    assert digest(ROOT / "run.py") == meta["harness_sha256"]
    assert digest(partial / "source.patch") == meta["source_patch_sha256"]
    for scenario, round_ in {(row["scenario"], row["round"]) for row in rows}:
        for flag in ["version", "help"]:
            assert (partial / "raw" / f"{scenario}-{round_}-cargo.{flag}").read_bytes() == (
                partial / "raw" / f"{scenario}-{round_}-struo.{flag}").read_bytes()
    assert meta["edit_prefix"] != json.loads((ROOT / "candidate-rerun/meta.json").read_text())["edit_prefix"]
    assert "292 passed; 0 failed; 7 ignored" in (ROOT / "verification/analysis-bin-tests.log").read_text()
    assert "56 passed; 1 failed" in (ROOT / "verification/deferred-graph-tests.log").read_text()
    assert (ROOT / "verification/clippy.status").read_text().strip() == "0"
    handoff = json.loads((ROOT / "verification/handoff-control.json").read_text())
    assert all(row["status"] == 0 and row["executed"] == "ranran" for row in handoff)
    assert [row["binary_sha256"] for row in handoff] == [pins["baseline"], pins["candidate"]]
    assert digest(ROOT / "source.patch") == pins["source_patch_sha256"]
    assert digest(ROOT / "baseline.patch") == pins["baseline_patch_sha256"]
    subprocess.run([sys.executable, str(ROOT / "compare.py")], check=True)
    if args.live:
        repo = ROOT.parents[4]
        assert all(digest(repo / path) == expected for path, expected in pins["source_hashes"].items())
        state = Path("/home/user/helix-benchmark-state")
        assert digest(state / "struo-compact-graph") == pins["baseline"]
        assert digest(state / "struo-post-replay") == pins["candidate"]
        assert not subprocess.check_output(["git", "diff", "--", "helix-term/src", "helix-core/src"], cwd=state / "work")
        print("PASS live: 23 source hashes, both executables, restored Helix sources")
    print("PASS offline: 438 complete-population builds plus 76 interrupted builds; 257 matching output pairs; 15 semantic changes/reverts; summaries, traces, graph inventories and source provenance")


if __name__ == "__main__":
    main()
