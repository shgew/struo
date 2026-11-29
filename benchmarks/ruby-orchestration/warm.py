#!/usr/bin/env python3
"""Pair warm full CLI tests with native runs of the same pinned Ruby starters."""

import argparse
from datetime import datetime, timezone
import json
import math
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import statistics
import subprocess
import tempfile

from run import ROOT, checked, command, sha256, write_json


def validate(kind, variant, cwd, evidence, sources):
    if variant != "native":
        out = cwd / ".struo/out/tests/test/test_results.json"
        shutil.copyfile(out, evidence / out.name)
        report = json.loads(out.read_bytes())
        assert report["summary"]["total"] == report["summary"]["passed"] == 2, report
        if kind == "minitest":
            assert sorted(case["id"] for case in report["cases"]) == [f"tests::{p}" for p in sources]
        else:
            assert sorted(case["id"] for case in report["cases"]) == [f"tests::./{p}[1:1]" for p in sources]
        out = cwd / ".struo/test-manifests/tests/manifest.json"
        shutil.copyfile(out, evidence / "manifest.json")
        manifest = json.loads(out.read_bytes())
        assert manifest.pop("discovery_fingerprint"), manifest
        del manifest["id"]
        return manifest
    elif kind == "rspec":
        out = cwd / "native.json"
        shutil.copyfile(out, evidence / out.name)
        report = json.loads(out.read_bytes())
        assert sorted((case["id"], case["status"]) for case in report["examples"]) == [
            (f"./{p}[1:1]", "passed") for p in sources
        ]
    else:
        text = (evidence / "stdout").read_text()
        assert re.findall(r"(\d+) runs, (\d+) assertions, (\d+) failures, (\d+) errors, (\d+) skips", text) == [
            ("1", "1", "0", "0", "0"), ("1", "1", "0", "0", "0")
        ], text


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("results", type=Path)
    parser.add_argument("--base", required=True)
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--rounds", type=int, default=20)
    opts = parser.parse_args()
    assert opts.rounds > 0
    binary = opts.binary.resolve(strict=True)
    binaries = {"struo": binary}
    if opts.candidate:
        binaries["candidate"] = opts.candidate.resolve(strict=True)
    variants = (*binaries, "native")
    ruby, rspec = (Path(shutil.which(name)) for name in ("ruby", "rspec"))
    raw = opts.results.resolve() / "raw"
    raw.mkdir(parents=True, exist_ok=False)
    base = command(["git", "rev-parse", opts.base], cwd=ROOT)
    write_json(raw.parent / "meta.json", {
        "base": base, "rounds": opts.rounds, "host": platform.platform(),
        "utc": datetime.now(timezone.utc).isoformat(),
        "visible_cpus": os.cpu_count(),
        "visible_memory_bytes": os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES"),
        "ruby": command([ruby, "--version"]), "rspec": command([rspec, "--version"]),
        "minitest": command([ruby, "-rminitest", "-e", "print Minitest::VERSION"]),
        "sha256": {name: sha256(path) for name, path in {**binaries, "ruby": ruby, "rspec": rspec}.items()},
    })
    samples = []
    with tempfile.TemporaryDirectory(prefix="struo-ruby-warm-") as temp:
        work = {}
        for kind in ("rspec", "minitest"):
            prefix = f"crates/struo-frontend/prelude/examples/{kind}-test-minimal/"
            files = command(["git", "ls-tree", "-r", "--name-only", base, prefix], cwd=ROOT).splitlines()
            sources = sorted(path.removeprefix(prefix) for path in files if path.endswith(".rb"))
            assert len(sources) == 2
            for variant in variants:
                root = Path(temp) / kind / variant
                cwd = root / "workspace"
                env = {**os.environ, "STRUO_CHANGE_TRACKER": "off", "STRUO_CACHE_PROVIDER": "local",
                       **{f"XDG_{key}_HOME": str(root / key) for key in ("DATA", "CONFIG", "CACHE", "STATE")}}
                for path in files:
                    dest = cwd / path.removeprefix(prefix)
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_bytes(subprocess.check_output(["git", "show", f"{base}:{path}"], cwd=ROOT))
                if variant in binaries:
                    argv = [binaries[variant], "test", "tests", "--format", "json"]
                elif kind == "rspec":
                    argv = [rspec, *sources, "--format", "RSpec::Core::Formatters::JsonFormatter", "--out", "native.json"]
                else:
                    script = " && ".join(shlex.join([str(ruby), path]) for path in sources)
                    argv = ["/bin/sh", "-c", script]
                work[kind, variant] = cwd, env, argv, sources
        for turn in range(-1, opts.rounds):
            kinds = ("rspec", "minitest") if turn % 2 == 0 else ("minitest", "rspec")
            for kind in kinds:
                offset = turn % len(variants)
                order = variants[offset:] + variants[:offset]
                if len(variants) == 3 and turn % 2:
                    order = order[::-1]
                pair = []
                manifests = []
                for variant in order:
                    cwd, env, argv, sources = work[kind, variant]
                    evidence = raw / f"{turn + 1:02}-{kind}-{variant}"
                    evidence.mkdir()
                    if variant == "native" and kind == "rspec":
                        (cwd / "native.json").unlink(missing_ok=True)
                    seconds, rss = checked(argv, cwd, env, evidence)
                    if variant in binaries:
                        result = json.loads((evidence / "stdout").read_bytes())
                        assert result["cache"] == ("miss" if turn == -1 else "hit"), result
                    manifest = validate(kind, variant, cwd, evidence, sources)
                    if manifest is not None:
                        manifests.append(manifest)
                    pair.append({"variant": variant, "seconds": seconds, "peak_rss_kib": rss})
                assert all(manifest == manifests[0] for manifest in manifests), manifests
                if turn >= 0:
                    samples.append({"round": turn + 1, "kind": kind, "pair": pair})
    write_json(raw.parent / "samples.json", samples)
    summary = {}
    for kind in ("rspec", "minitest"):
        summary[kind] = {}
        for variant in variants:
            values = sorted(row["seconds"] for sample in samples if sample["kind"] == kind
                            for row in sample["pair"] if row["variant"] == variant)
            summary[kind][variant] = {"median_s": statistics.median(values),
                                      "p95_s": values[math.ceil(.95 * len(values)) - 1]}
    write_json(raw.parent / "summary.json", summary)
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
