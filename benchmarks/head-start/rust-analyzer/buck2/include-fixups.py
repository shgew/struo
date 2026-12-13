#!/usr/bin/env python3
"""Build with Buck2 and add reindeer `extra_srcs` fixups for included files.

Crates such as boxcar `include_str!("../README.md")`. Reindeer only lists Rust
sources, so each such file needs an `extra_srcs` fixup. This builds, adds a
fixup for every vendored file rustc could not read, rebuckifies, and repeats
until the build succeeds or fails for another reason.

usage: include-fixups.py CHECKOUT METADATA_JSON  (with reindeer and buck2 on PATH)
"""
import re
import subprocess
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
generate = Path(__file__).resolve().parent / "generate.py"
missing = re.compile(r"couldn't (?:read|find file) `?[^`\s]*/__srcs/vendor/([^/`\s]+)/([^`\s:]+)`?")
for _ in range(60):
    build = subprocess.run(["buck2", "build", "//:rust-analyzer", "--console", "simple", "--keep-going"],
                           cwd=root, capture_output=True, text=True)
    if build.returncode == 0:
        print("build succeeded")
        sys.exit(0)
    found = set(missing.findall(build.stderr))
    if not found:
        print(build.stderr[-4000:])
        sys.exit(build.returncode)
    for directory, path in sorted(found):
        crate = re.match(r"(.+)-\d+\.\d+\.\d+.*", directory).group(1)
        resolved = Path(path)
        parts = []
        for part in resolved.parts:
            if part == "..":
                parts.pop()
            elif part != ".":
                parts.append(part)
        # An included Rust file usually includes its siblings, as icu's
        # generated data/mod.rs does.
        relative = "/".join(parts[:-1] + ["**"]) if parts[-1].endswith(".rs") else "/".join(parts)
        fixup = root / "third-party" / "fixups" / crate / "fixups.toml"
        fixup.parent.mkdir(parents=True, exist_ok=True)
        text = fixup.read_text() if fixup.exists() else ""
        if "extra_srcs" in text:
            text = text.replace("extra_srcs = [", f'extra_srcs = ["{relative}", ', 1)
        else:
            text = f'extra_srcs = ["{relative}"]\n' + text
        fixup.write_text(text)
        print(f"{crate}: extra_srcs {relative}")
    subprocess.run(["reindeer", "buckify"], cwd=root, check=True, capture_output=True)
    subprocess.run([sys.executable, str(generate), str(root), sys.argv[2]], cwd=root, check=True)
sys.exit("too many rounds")
