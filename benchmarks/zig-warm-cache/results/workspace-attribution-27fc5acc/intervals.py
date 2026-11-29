from datetime import datetime
from pathlib import Path
from statistics import median
import json
import sys
import tarfile

root = Path(sys.argv[1])
markers = (
    "reused cached prelude schemas",
    "workspace timing: built-in schemas cloned",
    "workspace timing: workspace module schemas collected",
    "workspace timing: target schemas ready",
    "workspace timing: native schemas ready",
    "workspace timing: native seeds merged",
    "workspace timing: loading validated",
    "zig timing: workspace targets ready",
)
labels = (
    "built_in_schema_clone", "workspace_module_schema_collection", "schema_finish",
    "native_schema_lookup", "native_marker_scan_seed_and_merge", "validate_current",
    "return_and_drop",
)
rows = [json.loads(line) for line in (root / "samples.jsonl").read_text().splitlines()]
samples = []
for mode in ("baseline", "candidate"):
    phases = json.loads((root / f"{mode}-phases.json").read_text())["samples"]
    warm = [row for row in rows if row["mode"] == mode and row["phase"] != "seed"]
    assert len(phases) == len(warm) == 40
    with tarfile.open(root / f"{mode}-sessions.tar.gz") as archive:
        for phase, row in zip(phases, warm, strict=True):
            assert (phase["round"], phase["phase"]) == (row["round"], row["phase"])
            expected = markers if mode == "candidate" else (markers[0], markers[-1])
            events = []
            for line in archive.extractfile(phase["session"]):
                event = json.loads(line)
                marker = event["fields"].get("message")
                if marker in expected:
                    events.append((marker, datetime.fromisoformat(event["timestamp"])))
            assert tuple(mark for mark, _ in events) == expected
            times = [timestamp for _, timestamp in events]
            sample = {"mode": mode, "phase": row["phase"], "round": row["round"],
                      "wall_ms": row["wall_ns"] / 1e6,
                      "workspace_interval_ms": (times[-1] - times[0]).total_seconds() * 1000}
            if mode == "candidate":
                sample.update(zip(labels, ((b - a).total_seconds() * 1000
                                           for a, b in zip(times, times[1:])), strict=True))
            samples.append(sample)

medians = {}
for mode in ("baseline", "candidate"):
    medians[mode] = {}
    for phase in ("no-op", "edit"):
        modes = [s for s in samples if s["mode"] == mode and s["phase"] == phase]
        medians[mode][phase] = {key: median(s[key] for s in modes) for key in modes[0]
                                if key not in ("mode", "phase", "round")}
print(json.dumps({"medians": medians, "samples": samples}, indent=2))
