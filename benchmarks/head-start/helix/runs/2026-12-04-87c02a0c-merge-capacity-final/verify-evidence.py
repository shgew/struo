"""Verify the final comparison and retain checks for rejected/interrupted trials."""
import collections
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
RUNS = ROOT.parent
PREFIX = "2026-12-04-87c02a0c-"


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def run(directory, script, *args):
    subprocess.run([sys.executable, str(directory / script), *args], check=True)


def main():
    initial = RUNS / (PREFIX + "merged-paths")
    rejected = RUNS / (PREFIX + "merged-paths-reprimed")
    prototype = RUNS / (PREFIX + "merge-capacity")
    run(initial, "check.py", "before")
    run(rejected, "verify.py")
    run(prototype, "check.py", "before")
    run(ROOT, "verify.py")
    for directory in [initial, rejected, prototype, ROOT]:
        pins = json.loads((directory / "pins.json").read_text())
        assert digest(directory / "source.patch") == pins["source_patch_sha256"]
        assert digest(directory / "baseline.patch") == pins["baseline_patch_sha256"]
    samples = [json.loads(line) for line in (prototype / "candidate/samples.jsonl").read_text().splitlines()]
    assert len(samples) == 146 and all(row["status"] == 0 for row in samples)
    meta = json.loads((prototype / "candidate/meta.json").read_text())
    assert digest(prototype / "run.py") == meta["harness_sha256"]
    assert digest(prototype / "original-driver.py") == meta["original_driver_sha256"]
    pairs = collections.defaultdict(dict)
    for sample in samples:
        scenario, round_, tool = sample["scenario"], sample["round"], sample["tool"]
        assert tool not in pairs[scenario, round_]
        pairs[scenario, round_][tool] = sample
        assert sample["argv"] == meta["native_argv" if tool == "cargo" else "struo_argv"]
    assert len(pairs) == 73
    for (scenario, round_), pair in pairs.items():
        assert set(pair) == {"cargo", "struo"}
        for flag in ["version", "help"]:
            outputs = [(prototype / "candidate/raw" / f"{scenario}-{round_}-{tool}.{flag}").read_bytes() for tool in pair]
            assert outputs[0] == outputs[1]
            if flag == "version":
                prefix = f"helix-probe-{meta['edit_prefix']}-{round_} " if scenario == "semantic-change" else "helix "
                assert outputs[0].startswith(prefix.encode())
    assert not (prototype / "candidate/validation.json").exists()
    assert not (prototype / "after").exists()
    assert "AssertionError" in (prototype / "candidate.log").read_text()
    assert "104/100" in (prototype / "verification/clippy.log").read_text()
    assert (prototype / "verification/clippy.status").read_text().strip() == "101"
    controls = json.loads((initial / "verification/handoff-control.json").read_text())
    assert len(controls) == 2 and all(row["status"] == 0 and row["executed"] == "ranran" for row in controls)
    assert (initial / "verification/deferred-graph-tests.status").read_text().strip() == "101"
    for check in ["analysis-bin-tests", "clippy"]:
        assert (ROOT / "verification" / f"{check}.status").read_text().strip() == "0"
    print("PASS combined: 1,314 successful builds,657 matching output pairs; rejected cache trial and superseded prototype retained separately; known integration and prototype lint/source-guard failures preserved")


if __name__ == "__main__":
    main()
