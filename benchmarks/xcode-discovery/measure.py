#!/usr/bin/env python3
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for data in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(data)
    return digest.hexdigest()


def capture(*argv):
    return subprocess.check_output(argv, text=True).strip()


def main():
    cli = argparse.ArgumentParser()
    cli.add_argument("--before", type=Path, required=True)
    cli.add_argument("--after", type=Path)
    cli.add_argument("--output", type=Path, required=True)
    cli.add_argument("--rounds", type=int, default=20)
    cli.add_argument("--probe", action="store_true", help="trace host tools in a separate run")
    cli.add_argument("--native", action="store_true", help="include xcodebuild in the paired run")
    cli.add_argument("--xcconfig-settings", type=int, default=0, help="add a generated project xcconfig of this size")
    cli.add_argument("--shared-xcconfig", action="store_true", help="also use the generated xcconfig on both targets")
    args = cli.parse_args()
    if args.rounds < 1 or args.xcconfig_settings < 0:
        cli.error("rounds must be positive and xcconfig-settings must be nonnegative")
    if args.shared_xcconfig and not args.xcconfig_settings:
        cli.error("--shared-xcconfig requires --xcconfig-settings")
    binaries = {"before": args.before.resolve()}
    if args.after:
        binaries["after"] = args.after.resolve()
    modes = list(binaries) + (["native"] if args.native else [])
    fixture = Path(__file__).resolve().parents[2] / "fixtures/xcode_native_extension"
    args.output.mkdir(parents=True, exist_ok=False)
    rows = []
    with tempfile.TemporaryDirectory(prefix="struo-xcode-discovery-") as scratch:
        scratch = Path(scratch)
        probe_log = scratch / "probes.tsv"
        if args.probe:
            wrappers = scratch / "wrappers"
            wrappers.mkdir()
            for name in ("plutil", "xcrun"):
                wrapper = wrappers / name
                wrapper.write_text(
                    '#!/bin/bash\n'
                    f'/usr/bin/{name} "$@"\nstatus=$?\n'
                    f'printf "%s\\t%s\\n" {name} "$*" >> "{probe_log}"\nexit "$status"\n'
                )
                wrapper.chmod(0o755)

        def trial(mode, scenario, index, order, expected):
            root = scratch / mode / "workspace"
            env = os.environ | {
                "XDG_CACHE_HOME": str(root.parent / "cache"),
                "STRUO_CHANGE_TRACKER": "0",
                "STRUO_LOG": "debug",
            }
            if args.probe:
                env["PATH"] = str(wrappers) + ":" + env["PATH"]
                probe_log.write_text("")
            if mode == "native":
                command = ["/usr/bin/xcodebuild", "-project", "Native.xcodeproj", "-target", "Host",
                           "-configuration", "Debug", "-sdk", "macosx", "-quiet"]
                if scenario == "discovery":
                    command += ["-showBuildSettings"]
                else:
                    command += ["build"]
                command += [f"SYMROOT={root.parent / 'products'}", f"OBJROOT={root.parent / 'objects'}",
                            "CODE_SIGN_IDENTITY=-"]
            else:
                query = ["query", "graph-fingerprint", "--no-sources"]
                command = [binaries[mode], "-C", root, "--format", "json",
                           *(query if scenario == "discovery" else ["build", "Host"])]
            started = time.perf_counter_ns()
            proc = subprocess.run(
                command, cwd=root, env=env, text=True, capture_output=True, timeout=120,
            )
            elapsed = time.perf_counter_ns() - started
            label = f"{scenario}-{index:02}-{mode}"
            (args.output / f"{label}.stdout").write_text(proc.stdout)
            (args.output / f"{label}.stderr").write_text(proc.stderr)
            proc.check_returncode()
            row = {"mode": mode, "scenario": scenario, "round": index, "order": order, "wall_ns": elapsed}
            if args.probe:
                row["host_probes"] = [line.replace(str(root), "$WORKSPACE") for line in probe_log.read_text().splitlines()]
            if scenario == "discovery":
                if mode == "native":
                    if "Build settings for action" not in proc.stdout or "PRODUCT_NAME = Host" not in proc.stdout:
                        raise ValueError(f"{label}: missing Host build settings")
                else:
                    row["graph_digest"] = json.loads(proc.stdout)["digest"]
            else:
                app = (root.parent / "products/Debug/Host.app" if mode == "native"
                       else root / ".struo/out/Host/Host.app")
                row["app_stdout"] = capture(app / "Contents/MacOS/Host")
                if row["app_stdout"] != expected:
                    raise ValueError(f"{label}: expected {expected!r}, got {row['app_stdout']!r}")
                if not (app / "Contents/PlugIns/Widget.appex/Contents/MacOS/Widget").is_file():
                    raise ValueError(f"{label}: embedded extension missing")
            rows.append(row)
            with (args.output / "samples.jsonl").open("a") as samples:
                print(json.dumps(row), file=samples)

        for mode in modes:
            root = scratch / mode / "workspace"
            shutil.copytree(fixture, root)
            project = root / "Native.xcodeproj/project.pbxproj"
            original = project.read_text()
            old = "buildPhases = (ENVIRONMENT, PREPARE, HOST_SOURCES)"
            assert original.count(old) == 1
            project_text = original.replace(old, "buildPhases = (HOST_SOURCES)")
            if args.native:
                project_text = project_text.replace("buildPhases = (HOST_SOURCES)", "buildPhases = (HOST_SOURCES, EMBED)")
                project_text = project_text.replace("name = Host; productType", "name = Host; productReference = HOST_PRODUCT; productType")
                project_text = project_text.replace("name = Widget; productType", "name = Widget; productReference = WIDGET_PRODUCT; productType")
                project_text = project_text.replace("ENABLE_TESTABILITY = YES;", "ENABLE_TESTABILITY = YES; ALWAYS_SEARCH_USER_PATHS = NO;")
                project_text = project_text.replace("PRODUCT_NAME = Host;", "PRODUCT_NAME = Host; GENERATE_INFOPLIST_FILE = YES;")
                project_text = project_text.replace(" objects = {", ''' objects = {
  HOST_PRODUCT = {isa = PBXFileReference; explicitFileType = wrapper.application; path = Host.app; sourceTree = BUILT_PRODUCTS_DIR; };
  WIDGET_PRODUCT = {isa = PBXFileReference; explicitFileType = wrapper.app-extension; path = Widget.appex; sourceTree = BUILT_PRODUCTS_DIR; };
  EMBED_FILE = {isa = PBXBuildFile; fileRef = WIDGET_PRODUCT; settings = {ATTRIBUTES = (CodeSignOnCopy, RemoveHeadersOnCopy); }; };
  EMBED = {isa = PBXCopyFilesBuildPhase; dstPath = ""; dstSubfolderSpec = 13; files = (EMBED_FILE); name = "Embed App Extensions"; };
''')
            if args.xcconfig_settings:
                project_text = project_text.replace(" objects = {", ''' objects = {
  BENCH_CONFIG = {isa = PBXFileReference; lastKnownFileType = text.xcconfig; path = Benchmark.xcconfig; sourceTree = "<group>"; };
''')
                project_text = project_text.replace("children = (MAIN", "children = (BENCH_CONFIG, MAIN")
                configurations = ["PROJECT_DEBUG"] + (["HOST_DEBUG", "WIDGET_DEBUG"] if args.shared_xcconfig else [])
                for configuration in configurations:
                    before = f"{configuration} = {{isa = XCBuildConfiguration;"
                    assert project_text.count(before) == 1
                    project_text = project_text.replace(before, before + " baseConfigurationReference = BENCH_CONFIG;")
                (root / "Benchmark.xcconfig").write_text("".join(
                    f"BENCH_SETTING_{index:04} = value{index:04}\n" for index in range(args.xcconfig_settings)
                ))
            project.write_text(project_text)
            (root / "Host/main.swift").write_text('print("native" + helperValue)\n')
            subprocess.run(["git", "init", "-q", root], check=True)
            trial(mode, "seed", 0, 0, "native host")

        for index in range(1, args.rounds + 1):
            if len(modes) > 2:
                first = (index - 1) % len(modes)
                order = modes[first:] + modes[:first]
            else:
                order = modes[:: 1 if index % 2 else -1]
            for scenario in ("discovery", "no-op", "warm-edit"):
                for position, mode in enumerate(order):
                    root = scratch / mode / "workspace"
                    if scenario == "warm-edit":
                        (root / "Host/Helper.swift").write_text(f'let helperValue = " host {index:02}"\n')
                    expected = f"native host {index:02}" if scenario == "warm-edit" else (
                        "native host" if index == 1 else f"native host {index - 1:02}"
                    )
                    trial(mode, scenario, index, position, expected)

    discovery_digests = {row["graph_digest"] for row in rows if "graph_digest" in row}
    if len(discovery_digests) != 1:
        raise ValueError(f"graph fingerprints changed across trials: {discovery_digests}")
    summary = {}
    for scenario in ("seed", "discovery", "no-op", "warm-edit"):
        summary[scenario] = {}
        for mode in modes:
            times = sorted(row["wall_ns"] / 1e9 for row in rows if row["scenario"] == scenario and row["mode"] == mode)
            summary[scenario][mode] = {
                "n": len(times), "median_s": statistics.median(times), "max_s": max(times),
                "exploratory_p95_s": times[math.ceil(0.95 * len(times)) - 1] if len(times) >= 20 else None,
            }
    report = {
        "xcode": capture("xcodebuild", "-version"),
        "host": capture("sw_vers"), "cpu": capture("uname", "-m"),
        "vcpus": capture("sysctl", "-n", "hw.ncpu"),
        "memory_bytes": capture("sysctl", "-n", "hw.memsize"),
        "development_directory": capture("xcode-select", "-p"),
        "fixture_files": {str(path.relative_to(fixture)): sha256(path) for path in sorted(fixture.rglob("*")) if path.is_file()},
        "binaries": {mode: sha256(path) for mode, path in binaries.items()},
        "instrumented": args.probe, "xcconfig_settings": args.xcconfig_settings,
        "shared_xcconfig": args.shared_xcconfig, "summary": summary,
    }
    (args.output / "summary.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
