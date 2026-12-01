import importlib.util
import json
import statistics
import sys
import tempfile
from pathlib import Path

spec = importlib.util.spec_from_file_location("pytest_pair", "benchmarks/pytest-orchestration/run.py")
harness = importlib.util.module_from_spec(spec)
spec.loader.exec_module(harness)

binary, output = map(Path, sys.argv[1:])
output.mkdir(parents=True)
with tempfile.TemporaryDirectory(prefix="struo-pytest-scan-") as temp:
    work = Path(temp)
    root, home = (work / name for name in ("work", "home"))
    home.mkdir()
    files = harness.make_fixture(root, 2500)
    for edit in range(8):
        record = output / ("seed" if not edit else f"edit-{edit}")
        sample = harness.run(binary, root, home, files, edit, "edit" if edit else "seed", record, True)
        events = [json.loads(line)["fields"] for line in (record / "session.jsonl").read_text().splitlines()]
        phases = [event for event in events if event.get("message") == "pytest phase profile"]
        lines = (record / "stderr.txt").read_text().splitlines()
        scans = []
        for line in lines:
            if line.startswith("native-membership "):
                _, caller, schemas, entries, ns = line.split()
                scans.append(dict(caller=caller, schemas=int(schemas), entries=int(entries), ms=int(ns) / 1e6))
        assert scans
        harness.dump(record / "profile.json", dict(sample=sample, scans=scans, phases=phases))

runs = [json.loads((output / f"edit-{edit}" / "profile.json").read_text()) for edit in range(1, 8)]
order = [scan["caller"] for scan in runs[0]["scans"]]
assert all([scan["caller"] for scan in run["scans"]] == order for run in runs)
columns = list(zip(*(run["scans"] for run in runs), strict=True))
means = [dict(caller=col[0]["caller"], schemas=col[0]["schemas"], entries=col[0]["entries"], median_ms=statistics.median(scan["ms"] for scan in col)) for col in columns]
harness.dump(output / "summary.json", dict(scans=means, median_sum_ms=statistics.median(sum(scan["ms"] for scan in run["scans"]) for run in runs)))
