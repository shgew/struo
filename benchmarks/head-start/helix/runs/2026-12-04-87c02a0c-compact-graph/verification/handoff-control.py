"""Run the failing integration fixture through both pinned release binaries."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[5]
source = (REPO / "crates/struo-cli/tests/deferred_graph.rs").read_text()
module = source.split("async fn scheduled_handoff_rejects_insufficient_usable_memory_without_hanging()", 1)[1].split('let module = r#"', 1)[1].split('"#;', 1)[0]
(HERE / "handoff-fixture.star").write_text(module)
results = []
for name, binary in [
    ("baseline", "/home/user/helix-benchmark-state/struo-complete-inputs"),
    ("candidate", "/home/user/helix-benchmark-state/struo-compact-graph"),
]:
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        work, home = root / "work", root / "home"
        (work / "modules").mkdir(parents=True)
        home.mkdir()
        (work / "modules/graph.star").write_text(module)
        (work / "struo.toml").write_text('[modules]\npaths = ["modules/*.star"]\n\n[[target]]\nname = "app"\nkind = "project"\n')
        for file, value in [("left.json", '["gamma","alpha"]'), ("right.json", '["beta","alpha"]')]:
            (work / file).write_text(value)
        env = dict(os.environ, HOME=str(home), XDG_CACHE_HOME=str(home / "cache"),
                   XDG_STATE_HOME=str(home / "state"), STRUO_CHANGE_TRACKER="0", STRUO_CACHE_PROVIDER="local")
        env.pop("TUIST_TOKEN", None)
        argv = [binary, "-C", str(work), "--format", "json", "--memory-limit", "1GiB", "--cpu-limit", "2", "test", "--jobs", "2"]
        output = subprocess.run(argv, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=35)
        (HERE / f"handoff-{name}.stdout").write_bytes(output.stdout)
        (HERE / f"handoff-{name}.stderr").write_bytes(output.stderr)
        with Path(binary).open("rb") as file:
            checksum = hashlib.file_digest(file, "sha256").hexdigest()
        results.append(dict(tool=name, binary=binary, binary_sha256=checksum, status=output.returncode,
                            executed=(work / "executed").read_text() if (work / "executed").exists() else None))
(HERE / "handoff-control.json").write_text(json.dumps(results, indent=2) + "\n")
print(json.dumps(results, indent=2))
