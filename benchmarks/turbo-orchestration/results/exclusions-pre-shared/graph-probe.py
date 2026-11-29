import hashlib
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

binaries = [Path(name).resolve() for name in sys.argv[1:3]]
packages = [{"name": f"package{i}", "path": f"packages/package{i}"} for i in range(12)]
tasks = []
for package in packages:
    for n in range(12):
        name = f"task{n}"
        tasks.append({"taskId": f"{package['name']}#{name}", "task": name,
                      "package": package["name"], "directory": package["path"],
                      "dependencies": [], "command": "node build.js",
                      "resolvedTaskDefinition": {
                          "outputs": [f"dist/{name}/{i}/{{assets,styles}}/**" for i in range(4)],
                      }})

with tempfile.TemporaryDirectory(prefix="turbo-resolver-probe-") as tmp:
    root = Path(tmp)
    work = root / "workspace"
    work.mkdir()
    (work / "struo.toml").write_text("[[target]]\nname='turbo'\nkind='turbo_workspace'\n[target.attrs]\ngraph_file='graph.json'\n")
    (work / "graph.json").write_text(json.dumps({"packages": packages, "dry": {"tasks": tasks}}))
    for package in packages:
        path = work / package["path"]
        path.mkdir(parents=True)
        (path / "package.json").write_text(json.dumps({"name": package["name"]}))
    env = {**os.environ, "HOME": tmp, "XDG_CACHE_HOME": str(root / "cache"),
           "XDG_STATE_HOME": str(root / "state"), "STRUO_CHANGE_TRACKER": "0",
           "STRUO_CACHE_PROVIDER": "local"}
    commands = [[str(binary), "-C", str(work), "--format", "json", "query", "targets"]
                for binary in binaries]
    runs = []
    output = None
    for pair in range(21):
        row = {}
        for mode in ([0, 1] if pair % 2 == 0 else [1, 0]):
            if (work / ".struo").exists():
                shutil.rmtree(work / ".struo")
            start = time.perf_counter()
            current = subprocess.run(commands[mode], env=env, capture_output=True, check=True)
            row[str(mode)] = time.perf_counter() - start
            result = json.loads(current.stdout)
            if output is None:
                output = result
            assert result == output
        if pair:
            runs.append(row)
print(json.dumps({"tasks": len(tasks), "output_patterns": len(tasks) * 4,
                  "binaries": [hashlib.file_digest(path.open("rb"), "sha256").hexdigest()
                               for path in binaries], "samples_s": runs,
                  "median_s": {mode: statistics.median(row[mode] for row in runs) for mode in ("0", "1")}},
                 indent=2))
