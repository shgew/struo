#!/usr/bin/env python3
"""Pair real Struo builds on the pinned Turbo workspace, without timing setup."""

import argparse
import hashlib
import io
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tarfile
import tempfile
import time


FIXTURE = "f818d6e8c5aadffed769f6b71bdff59c84c1d9d0"
TARGET = "_acme_web__build"
TOOLS = {"node": "v26.10.0", "pnpm": "10.19.0"}
ROOT = Path(__file__).resolve().parents[2]


def out(*argv, cwd=None):
    return subprocess.check_output(argv, cwd=cwd, text=True).strip()


def percentile(samples):
    return sorted(samples)[math.ceil(0.95 * len(samples)) - 1]


def binary_digests(binaries):
    digests = {}
    for mode, binary in binaries.items():
        if binary is not None:
            with binary.open("rb") as f:
                digests[mode] = hashlib.file_digest(f, "sha256").hexdigest()
    return digests


def setup(workspace, homes, fixture, large, tracker):
    workspace.mkdir(parents=True)
    with tarfile.open(fileobj=io.BytesIO(fixture)) as archive:
        archive.extractall(workspace, filter="data")
    (workspace / ".gitignore").write_text("node_modules/\n.struo/\n.turbo/\ndist/\nbuild/\n.cache/\n")
    if large:
        config = workspace / "turbo.json"
        graph = json.loads(config.read_text())
        graph["tasks"]["build"]["outputs"][:0] = [
            "dist/**/*", "dist/chunks/*.js", "dist/**/*.js"
        ]
        config.write_text(json.dumps(graph) + "\n")
        compiler = workspace / "tooling/compiler/bin.js"
        with compiler.open("a") as f:
            f.write("\nfs.mkdirSync('dist/chunks', { recursive: true });\n"
                    "for (let i = 0; i < 256; i++) fs.writeFileSync(`dist/chunks/${i}.js`, `module.exports = ${i};\\n`);\n")
    env = {"PATH": os.environ["PATH"], "HOME": str(homes), "LC_ALL": "C", "CI": "1",
           "TURBO_TELEMETRY_DISABLED": "1", "TURBO_NO_UPDATE_NOTIFIER": "1",
           "STRUO_CACHE_PROVIDER": "local", "STRUO_CHANGE_TRACKER": "1" if tracker else "0"}
    for name in ("CACHE", "CONFIG", "DATA", "STATE", "RUNTIME"):
        path = homes / name.lower()
        path.mkdir(parents=True, mode=0o700)
        env[f"XDG_{name}_{'DIR' if name == 'RUNTIME' else 'HOME'}"] = str(path)
    subprocess.run(["pnpm", "install", "--frozen-lockfile"], cwd=workspace, env=env, check=True)
    for args in [["init", "-q"], ["add", "."], ["-c", "user.name=benchmark", "-c",
                 "user.email=bench@example.invalid", "-c", "commit.gpgsign=false", "commit", "-qm", "Fixture"]]:
        subprocess.run(["git", *args], cwd=workspace, env=env, check=True)
    assert subprocess.check_output([workspace / "node_modules/.bin/turbo", "--version"],
                                   cwd=workspace, env=env, text=True).strip() == "2.11.13"
    return env


def run(binary, workspace, env, directory, value, cache, large):
    directory.mkdir(parents=True)
    command = [str(binary), "--cpu-limit", "2", "--memory-limit", "1GiB", "--format", "json", "build", TARGET]
    if binary is None:
        command = ["node_modules/.bin/turbo", "run", "build", "--filter=@acme/web",
                   "--concurrency=2", "--cache=local:rw,remote:", "--output-logs=none",
                   "--no-update-notifier"]
    start = time.perf_counter()
    result = subprocess.run(command, cwd=workspace, env=env, capture_output=True)
    seconds = time.perf_counter() - start
    (directory / "stdout.txt").write_bytes(result.stdout)
    (directory / "stderr.txt").write_bytes(result.stderr)
    (directory / "seconds.txt").write_text(f"{seconds:.9f}\n")
    result.check_returncode()
    if binary is None:
        text = result.stdout.decode()
        expected = "2 cached, 2 total" if cache == "hit" else "0 cached, 2 total"
        assert expected in text, text
    else:
        report = json.loads(result.stdout)
        assert report["cache"] == cache, report
    assert (workspace / "apps/web/build/index.html").read_text() == f"<h1>{value}, Turborepo!</h1>\n<!-- development -->\n"
    if large:
        assert all(
            (workspace / f"packages/core/dist/chunks/{i}.js").read_text() == f"module.exports = {i};\n"
            for i in range(256)
        )
    return seconds


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("before", "after", "results"):
        parser.add_argument(name, type=lambda path: Path(path).resolve())
    parser.add_argument("--pairs", type=int, default=20)
    parser.add_argument("--no-tracker", action="store_true")
    args = parser.parse_args()
    assert args.pairs > 0
    for tool, version in TOOLS.items():
        assert out(tool, "--version") == version, (tool, version)
    fixture = subprocess.check_output(["git", "archive", FIXTURE], cwd=ROOT)
    args.results.mkdir(parents=True)
    binaries = {"before": args.before, "after": args.after, "native": None}
    meta = {"fixture_tree": FIXTURE, "tools": TOOLS | {"turbo": "2.11.13"}, "pairs": args.pairs,
            "change_tracker": not args.no_tracker,
            "host": list(os.uname()), "cpus": os.cpu_count(),
            "binary_sha256": binary_digests(binaries)}
    (args.results / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    summary = {}
    with tempfile.TemporaryDirectory(prefix="struo-turbo-bench-") as tmp:
        for scenario in ("fixture", "overlap"):
            large = scenario == "overlap"
            parent = Path(tmp) / scenario
            samples = {mode: {"noop": [], "edit": []} for mode in binaries}
            environments = {}
            for mode, binary in binaries.items():
                workspace = parent / mode / "work"
                env = setup(workspace, parent / mode / "home", fixture, large, not args.no_tracker)
                environments[mode] = env
                run(binary, workspace, env, args.results / scenario / mode / "seed", "Hello", "miss", large)
            for i in range(args.pairs):
                modes = list(binaries)
                modes = modes[i % len(modes):] + modes[:i % len(modes)]
                if i % 2:
                    modes.reverse()
                for operation in ("noop", "edit"):
                    for mode in modes:
                        workspace = parent / mode / "work"
                        env = environments[mode]
                        value = "Hello" if i == 0 else f"Edit-{i}"
                        dest = args.results / scenario / mode / f"{i + 1:02d}" / operation
                        if operation == "edit":
                            value = f"Edit-{i + 1}"
                            (workspace / "packages/core/src/index.js").write_text(
                                f"exports.greeting = name => `{value}, ${{name}}!`;\n")
                        samples[mode][operation].append(run(binaries[mode], workspace, env, dest, value,
                                                            "miss" if operation == "edit" else "hit", large))
            for mode, binary in binaries.items():
                if binary is None:
                    continue
                shutil.copytree(parent / mode / "home/state/struo/logs", args.results / scenario / mode / "sessions")
            summary[scenario] = {operation: {
                **{mode: {"median_s": statistics.median(samples[mode][operation]),
                          "exploratory_p95_s": percentile(samples[mode][operation])} for mode in binaries},
                "after_slower_pairs": sum(a > b for a, b in zip(samples["after"][operation], samples["before"][operation])),
                "after_slower_than_native_pairs": sum(a > n for a, n in zip(samples["after"][operation], samples["native"][operation])),
            } for operation in ("noop", "edit")}
    assert binary_digests(binaries) == meta["binary_sha256"], "A benchmark executable changed during timing"
    (args.results / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
