#!/usr/bin/env python3
"""Pair full Struo RSpec coverage runs with the same two native examples."""

import argparse
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile

from run import ROOT, checked, command, sha256, write_json


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("results", type=Path)
    parser.add_argument("--base", required=True)
    parser.add_argument("--rounds", type=int, default=20)
    opts = parser.parse_args()
    binaries = {name: getattr(opts, name).resolve(strict=True) for name in ("before", "after")}
    runner = shutil.which("rspec")
    assert runner
    raw = opts.results.resolve() / "raw"
    raw.mkdir(parents=True)
    write_json(raw.parent / "meta.json", {
        "base": opts.base, "rounds": opts.rounds,
        "ruby": command(["ruby", "--version"]), "rspec": command([runner, "--version"]),
        "sha256": {key: sha256(path) for key, path in binaries.items()},
    })
    prefix = "crates/struo-frontend/prelude/examples/rspec-test-minimal/"
    fixture = command(["git", "ls-tree", "-r", "--name-only", opts.base, prefix], cwd=ROOT).splitlines()
    samples = []
    with tempfile.TemporaryDirectory(prefix="struo-rspec-direct-") as scratch:
        work, envs = {}, {}
        for name in (*binaries, "native"):
            root = Path(scratch) / name
            work[name] = root / "workspace"
            envs[name] = {**os.environ, "STRUO_CHANGE_TRACKER": "off", "STRUO_CACHE_PROVIDER": "local",
                          **{f"XDG_{key}_HOME": str(root / key) for key in ("STATE", "CACHE", "CONFIG", "DATA")}}
            for path in fixture:
                dest = work[name] / path.removeprefix(prefix)
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(subprocess.check_output(["git", "show", f"{opts.base}:{path}"], cwd=ROOT))
            (work[name] / "product.rb").write_text("def sample; 42; end\n")
            with (work[name] / "struo.toml").open("a") as manifest:
                manifest.write('\ncompact_inventory = true\ncoverage_per_test = true\ncoverage_sources = ["product.rb"]\n')
                if name == "after":
                    manifest.write("direct_inventory = true\n")
        for turn in range(-1, opts.rounds):
            order = ["before", "after"] if turn % 2 == 0 else ["after", "before"]
            order.insert(turn % 3, "native")
            pair, outputs = [], []
            for name in order:
                evidence = raw / f"{turn + 1:02}-{name}"
                evidence.mkdir()
                cwd = work[name]
                if name == "native":
                    argv = [runner, "spec", "--dry-run", "--format", "RSpec::Core::Formatters::JsonFormatter",
                            "--out", "native.json"]
                else:
                    argv = [binaries[name], "test", "tests", "--format", "json"]
                seconds, rss = checked(argv, cwd, envs[name], evidence)
                if name == "native":
                    report = cwd / "native.json"
                    ids = sorted("tests::" + item["id"] for item in json.loads(report.read_bytes())["examples"])
                else:
                    out = cwd / ".struo/out/tests/test"
                    report = out / "inventory.json"
                    ids = json.loads(report.read_bytes())["units"]
                    results = out / "test_results.json"
                    assert json.loads(results.read_bytes())["summary"]["passed"] == 2
                    shutil.copyfile(results, evidence / results.name)
                assert len(ids) == 2
                outputs.append(ids)
                shutil.copyfile(report, evidence / report.name)
                pair.append({"variant": name, "seconds": seconds, "peak_rss_kib": rss})
            assert all(ids == outputs[0] for ids in outputs)
            if turn >= 0:
                samples.append(pair)
    write_json(raw.parent / "samples.json", samples)
    summary = {}
    for name in (*binaries, "native"):
        values = sorted(row["seconds"] for pair in samples for row in pair if row["variant"] == name)
        summary[name] = {"median_s": statistics.median(values), "p95_s": values[math.ceil(.95 * len(values)) - 1]}
    write_json(raw.parent / "summary.json", summary)
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
