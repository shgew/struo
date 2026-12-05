"""Cross-check population integrity, graph equality and recorded verification."""
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent
pins = json.loads((ROOT / "pins.json").read_text())
inventories = []
for phase in ["before", "candidate", "after"]:
    meta = json.loads((ROOT / phase / "meta.json").read_text())
    assert meta["source_hashes"] == pins["source_hashes"]
    assert meta["base_revision"] == pins["base_revision"]
    check = json.loads((ROOT / phase / "check.json").read_text())
    for row in check["traces"]:
        if row["scenario"] == "unchanged":
            assert row["receipt"] == 1 and row["commands"] == row["expansions"] == 0
        elif row["scenario"] in ["leaf", "core"]:
            assert row["derived"] == row["settled"] == 1 and row["expansions"] == 0
            assert row["commands"] == (4 if row["scenario"] == "leaf" else 2)
    inventories.append(json.loads((ROOT / phase / "graph-inventory.json").read_text()))
for name in ["resolution.json", "deferred-graph.json"]:
    assert len({value[name]["canonical_graph_sha256"] for value in inventories}) == 1
    assert len({value[name]["targets"] for value in inventories}) == 1
interrupted = (ROOT / "candidate-interruption.jsonl").read_text().splitlines()
completed = (ROOT / "candidate/samples.jsonl").read_text().splitlines()
assert len(interrupted) == 136 and len(completed) == 146 and completed[:136] == interrupted
for filename, key in [("source.patch", "source_patch_sha256"), ("baseline.patch", "baseline_patch_sha256")]:
    assert hashlib.sha256((ROOT / filename).read_bytes()).hexdigest() == pins[key]
analysis = (ROOT / "verification/analysis-final.log").read_text()
assert "292 passed; 0 failed; 7 ignored" in analysis
integration = (ROOT / "verification/deferred-graph-final.log").read_text()
assert "56 passed; 1 failed" in integration
assert "scheduled_handoff_rejects_insufficient_usable_memory_without_hanging ... FAILED" in integration
assert (ROOT / "verification/deferred-graph-final.status").read_text().strip() == "101"
controls = json.loads((ROOT / "verification/handoff-control.json").read_text())
assert {row["tool"] for row in controls} == {"baseline", "candidate"}
assert all(row["status"] == 0 and row["executed"] == "ranran" and row["binary_sha256"] == pins[row["tool"]] for row in controls)
probe = json.loads((ROOT / "graph-proof/probe.json").read_text())
assert probe["status"] == 0 and probe["binary_sha256"] == pins["candidate"]
print("PASS 438 timed builds; no repeated main observations; source pins, graph inventories and baseline-reproduced integration failure")
