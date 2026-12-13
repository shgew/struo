#!/usr/bin/env python3
"""Run `reindeer vendor` until it stops rejecting broad version ranges.

Reindeer's deterministic resolver refuses requirements such as `>=0.59` that
span several semver-incompatible lanes. For each one it reports, this pins the
requirement to the compatibility lane of the version already in Cargo.lock, so
Buck2 builds the same versions Cargo does.

usage: narrow.py CHECKOUT  (with reindeer on PATH)
"""
import re
import subprocess
import sys
import tomllib
from pathlib import Path

root = Path(sys.argv[1]).resolve()
lock = tomllib.loads((root / "Cargo.lock").read_text())
versions = {}
for package in lock["package"]:
    versions.setdefault(package["name"], []).append(package["version"])

fixups = root / "third-party" / "fixups"
for _ in range(100):
    result = subprocess.run(["reindeer", "vendor"], cwd=root, capture_output=True, text=True)
    output = result.stdout + result.stderr
    match = re.search(r"requirement `([^ ]+) = \"[^\"]*(?:reindeer)[^\"]*\"`.*?(?:didn't match: ([^ ,]+).*?)?required by package `([^ ]+) v", output, re.S)
    if not match:
        print(output[-2000:])
        sys.exit(result.returncode)
    dependency, newest, dependent = match.groups()
    requirement = re.search(rf"requirement `{re.escape(dependency)} = \"([^\"]*)\"", output).group(1)
    lower = re.match(r">=\s*([0-9.]+)", requirement)
    # Packages for other platforms are absent from Cargo.lock; take the newest
    # version the resolver reported for them.
    locked = versions.get(dependency) or [newest]
    candidates = [v for v in locked if not lower or tuple(map(int, v.split(".")[:3])) >= tuple(map(int, (lower.group(1) + ".0.0").split(".")[:3]))] or locked
    chosen = max(candidates, key=lambda v: tuple(int(x) for x in re.findall(r"\d+", v)[:3]))
    major, minor, *_ = chosen.split(".")
    lane = f"^{major}" if major != "0" else f"^0.{minor}"
    path = fixups / dependent / "fixups.toml"
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a") as handle:
        handle.write(f'\n[resolver.dependencies.{dependency}]\nnarrow_to = "{lane}"\n')
    print(f"{dependent}: {dependency} {requirement} -> {lane} (locked {chosen})")
sys.exit("too many broad requirements")
