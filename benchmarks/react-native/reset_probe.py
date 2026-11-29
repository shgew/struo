#!/usr/bin/env python3
"""Compare Metro with and without reset on the same seeded Struo stage."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("workspace", type=Path, help="disposable seeded RN 0.86 starter")
    parser.add_argument("results", type=Path)
    args = parser.parse_args()
    workspace = args.workspace.resolve()
    stage = workspace / ".struo/out/AndroidBundle/project"
    scratch = workspace / ".struo/tmp/analysis/AndroidBundle"
    source = stage / "App.tsx"
    original = source.read_text()
    if original.count('templateFileName="App.tsx"') != 1:
        parser.error("unexpected source; this probe requires the pinned starter")
    args.results.mkdir(parents=True)
    with tempfile.TemporaryDirectory(prefix="metro-reset-", dir=workspace / ".struo/tmp") as temp:
        tmp = Path(temp)
        output = tmp / "output"
        bundle = output / "bundle"
        mapping = output / "bundle.map"
        assets = output / "assets"
        base = ["node", str(scratch / "run-react-native-command.js"), "bundle", "--platform", "android",
                "--dev", "false", "--minify", "true", "--entry-file", str(stage / "index.js"),
                "--bundle-output", str(bundle), "--sourcemap-output", str(mapping), "--assets-dest", str(assets),
                "--max-workers", "4", "--config", str(scratch / "metro.bundle.config.js")]
        samples = []
        try:
            for round_number in range(5):
                marker = f"RNResetProbe{round_number:03}"
                source.write_text(original.replace('templateFileName="App.tsx"', f'templateFileName="{marker}"'))
                hashes = []
                order = [True, False] if round_number % 2 == 0 else [False, True]
                for reset in order:
                    if output.exists():
                        shutil.rmtree(output)
                    assets.mkdir(parents=True)
                    private_tmp = tmp / ("reset" if reset else "retained")
                    private_tmp.mkdir(exist_ok=True)
                    dependencies = workspace / ".struo/out/Dependencies/javascript/node_modules"
                    env = {"PATH": os.environ["PATH"], "HOME": str(scratch / "home"), "TMPDIR": str(private_tmp),
                           "NODE_PATH": str(dependencies), "STRUO_REACT_NATIVE_PROJECT_ROOT": str(stage),
                           "STRUO_REACT_NATIVE_NODE_MODULES": str(dependencies),
                           "STRUO_REACT_NATIVE_METRO_CONFIG": str(stage / "metro.config.js")}
                    command = base + (["--reset-cache"] if reset else [])
                    with (args.results / f"{round_number}-{reset}.log").open("wb") as log:
                        start = time.perf_counter()
                        subprocess.run(command, cwd=stage, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
                        elapsed = time.perf_counter() - start
                    if marker.encode() not in bundle.read_bytes():
                        raise ValueError(f"stale Metro bundle for {marker}")
                    hashes.append({str(file.relative_to(output)): hashlib.sha256(file.read_bytes()).hexdigest()
                                   for file in sorted(output.rglob("*")) if file.is_file()})
                    samples.append({"round": round_number, "reset": reset, "seconds": elapsed,
                                    "outputs": hashes[-1], "command": command})
                if hashes[0] != hashes[1]:
                    raise ValueError(f"Metro output mismatch in round {round_number}")
                (args.results / "samples.json").write_text(json.dumps(samples, indent=2) + "\n")
        finally:
            source.write_text(original)


if __name__ == "__main__":
    main()
