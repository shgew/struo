from datetime import datetime
from pathlib import Path
from statistics import median
import json
import sys
import tarfile

root = Path(sys.argv[1])
phases = json.loads((root / "phases.json").read_text())["samples"]
markers = (
    "reused cached prelude schemas",
    "zig timing: workspace targets ready",
    "zig timing: compose analysis source",
    "zig timing: analysis source ready",
    "zig timing: analysis AST ready",
    "zig timing: analysis module evaluated",
    "zig timing: analysis prelude compiled",
    "zig timing: analysis engine ready",
    "zig timing: analysis memo ready",
    "zig timing: resolution key ready",
    "reused the derived graph",
)
names = (
    "targets_after_schema_hit", "target_kind_collection", "source_composition",
    "ast_parse", "globals_and_eval", "exports_schemas_and_freeze",
    "engine_after_compile", "analysis_memo_open", "resolution_key", "resolution_reuse",
)
samples = []
with tarfile.open(root / "candidate-sessions.tar.gz") as archive:
    for row in phases:
        events = {}
        for line in archive.extractfile(row["session"]):
            event = json.loads(line)
            name = event["fields"].get("message")
            if name in markers:
                assert name not in events
                events[name] = datetime.fromisoformat(event["timestamp"])
        assert tuple(events) == markers
        times = dict(zip(names, (
            (end - start).total_seconds() * 1000
            for start, end in zip(events.values(), list(events.values())[1:])
        ), strict=True))
        times["total_compile"] = (events[markers[6]] - events[markers[3]]).total_seconds() * 1000
        times["total_interval"] = (events[markers[-1]] - events[markers[0]]).total_seconds() * 1000
        assert abs(times["total_interval"] - row["schema_hit_to_graph_reuse_ms"]) < 1e-9
        samples.append({"phase": row["phase"], "round": row["round"], "ms": times})

summary = {}
for phase in ("no-op", "edit"):
    selected = [row["ms"] for row in samples if row["phase"] == phase]
    summary[phase] = {key: round(median(row[key] for row in selected), 4) for key in selected[0]}
print(json.dumps({"medians_ms": summary, "samples": samples}, indent=2))
