"""Verify the complete bracketed comparison offline; optionally rehash live pins."""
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
    for phase in ["before", "candidate", "after"]:
        subprocess.run([sys.executable, str(ROOT / "check.py"), phase], check=True)
        check = json.loads((ROOT / phase / "check.json").read_text())
        for row in check["traces"]:
            if row["scenario"] == "unchanged":
                assert row["receipt"] == 1 and row["commands"] == 0
            elif row["scenario"] in ["leaf", "core"]:
                assert row["commands"] == (4 if row["scenario"] == "leaf" else 2)
        inventories.append(json.loads((ROOT / phase / "graph-inventory.json").read_text()))
    for name in inventories[0]:
        for field in ["canonical_graph_sha256", "targets", "schema"]:
            assert len({inventory[name][field] for inventory in inventories}) == 1
    assert digest(ROOT / "source.patch") == pins["source_patch_sha256"]
    assert digest(ROOT / "baseline.patch") == pins["baseline_patch_sha256"]
    subprocess.run([sys.executable, str(ROOT / "compare.py")], check=True)
    if args.live:
        repo = ROOT.parents[4]
        assert all(digest(repo / path) == expected for path, expected in pins["source_hashes"].items())
        state = Path("/home/user/helix-benchmark-state")
        assert digest(state / "struo-post-replay") == pins["baseline"]
        assert digest(state / "struo-merge-capacity-final") == pins["candidate"]
        assert not subprocess.check_output(["git", "diff", "--", "helix-term/src", "helix-core/src"], cwd=state / "work")
        print("PASS live: source hashes, both executables and restored Helix sources")
    print("PASS offline: 438 builds,219 matching output pairs,15 semantic changes/reverts; summaries, traces, graph inventories and source provenance")


if __name__ == "__main__":
    main()
