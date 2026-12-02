#!/usr/bin/env python3
"""Compare fixed-selection package loading with native Go, excluding builds/downloads."""

import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time


def objects(data):
    decoder = json.JSONDecoder()
    text = data.decode().strip()
    result = []
    while text:
        value, end = decoder.raw_decode(text)
        result.append(value)
        text = text[end:].lstrip()
    return result


def run(argv, cwd, env):
    started = time.perf_counter()
    result = subprocess.run(argv, cwd=cwd, env=env, capture_output=True, check=True)
    return objects(result.stdout), time.perf_counter() - started


def normalized(records):
    fields = [
        "Name", "GoFiles", "CgoFiles", "CFiles", "CXXFiles", "MFiles", "HFiles",
        "FFiles", "SFiles", "SwigFiles", "SwigCXXFiles", "SysoFiles",
        "Imports", "TestImports", "XTestImports", "TestGoFiles", "XTestGoFiles",
        "EmbedFiles", "TestEmbedFiles", "XTestEmbedFiles", "CgoCFLAGS",
        "CgoCPPFLAGS", "CgoCXXFLAGS", "CgoFFLAGS", "CgoLDFLAGS",
        "CgoPkgConfig", "IgnoredGoFiles", "IgnoredOtherFiles",
    ]
    result = {}
    for record in records:
        if not record.get("Module") or record.get("ForTest") or record["ImportPath"].endswith(".test"):
            continue
        if record.get("Error"):
            raise ValueError(record["Error"])
        result[record["ImportPath"]] = {
            **{field: record.get(field) or [] for field in fields},
            "Module": record["Module"]["Path"],
            "Version": record["Module"].get("Version") or "",
        }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("--repetitions", type=int, default=5)
    args = parser.parse_args()
    project = args.project.resolve()
    env = {**os.environ, "GOWORK": "off", "GOFLAGS": "", "CGO_ENABLED": "0"}
    settings = json.loads(subprocess.check_output(["go", "env", "-json", "GOOS", "GOARCH", "GOROOT"], env=env))
    subprocess.run(["go", "mod", "download"], cwd=project, env=env, check=True)
    modules = objects(subprocess.check_output(["go", "list", "-m", "-json", "all"], cwd=project, env=env))
    main_module = next(module["Path"] for module in modules if module.get("Main"))
    modules = [{"Path": module["Path"], "Version": module.get("Version") or "",
                "Dir": (module.get("Replace") or module).get("Dir"), "Main": module.get("Main", False)}
               for module in modules]
    if any(not module["Dir"] for module in modules):
        raise ValueError("Acquire the fixed-selection module sources before measuring")
    source = (Path(__file__).resolve().parents[2] / "crates/struo-frontend/prelude/go_packages.star").read_text()
    source = source.split("_GO_PACKAGE_SCAN = r'''", 1)[1].split("'''", 1)[0]
    with tempfile.TemporaryDirectory(prefix="struo-go-loading-") as temporary:
        scratch = Path(temporary)
        program, binary, config = scratch / "main.go", scratch / "scanner", scratch / "config.json"
        program.write_text(source)
        subprocess.run(["go", "build", "-o", binary, program], env={**env, "GO111MODULE": "off"}, check=True)
        native = ["go", "list", "-e", "-deps", "-test", "-json", "./..."]
        expected, native_cold = run(native, project, {**env, "GOCACHE": str(scratch / "native-cache")})
        packages = [record["ImportPath"] for record in expected
                    if record.get("Module", {}).get("Main") and not record.get("ForTest")
                    and not record["ImportPath"].endswith(".test")]

        def owned():
            records, elapsed = {}, 0
            for package in packages:
                relative = package[len(main_module):].lstrip("/")
                config.write_text(json.dumps({**settings, "Modules": modules, "Module": main_module,
                                              "Pattern": "./" + relative if relative else ".", "Tests": True}))
                loaded, duration = run([str(binary), str(config)], project, env)
                elapsed += duration
                records.update(normalized(loaded))
            return records, elapsed

        actual, owned_cold = owned()
        expected = normalized(expected)
        if actual != expected:
            print(json.dumps({"owned": actual, "native": expected}, indent=2))
            raise AssertionError("Owned package graph differs from native oracle")
        owned_warm, native_warm = [], []
        for _ in range(args.repetitions):
            loaded, duration = owned()
            assert loaded == expected
            owned_warm.append(duration)
            loaded, duration = run(native, project, {**env, "GOCACHE": str(scratch / "native-cache")})
            assert normalized(loaded) == expected
            native_warm.append(duration)
        print(json.dumps({
            "revision": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=project, text=True).strip(),
            "settings": settings, "modules": modules, "packages": len(expected),
            "first_party_packages": len(packages), "graph": expected,
            "timing_scope": "Package loading only; fixed module map from native oracle; helper compilation and acquisition excluded. First invocation is process-cold, not OS-page-cache cold.",
            "seconds": {"owned_first": owned_cold, "native_first": native_cold,
                        "owned_warm": owned_warm, "native_warm": native_warm,
                        "owned_warm_median": statistics.median(owned_warm),
                        "native_warm_median": statistics.median(native_warm)},
        }, indent=2))


if __name__ == "__main__":
    main()
