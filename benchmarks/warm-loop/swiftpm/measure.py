#!/usr/bin/env python3
"""Pair Struo binaries on the same deterministic native SwiftPM project."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import time


MANIFEST = """// swift-tools-version: 5.9
import PackageDescription
let package = Package(
    name: "Orchestration",
    products: [.executable(name: "Runner", targets: ["Runner"])],
    targets: [.target(name: "Core"), .executableTarget(name: "Runner", dependencies: ["Core"])]
)
"""
CORE = "Sources/Core/Value.swift"
LEAF = "Sources/Runner/main.swift"


def write_fixture(root):
    root.mkdir(parents=True)
    (root / "Package.swift").write_text(MANIFEST)
    for path in (CORE, LEAF):
        (root / path).parent.mkdir(parents=True)
    write_values(root, 10, 2)
    subprocess.run(["git", "init", "-q", root], check=True)


def write_values(root, core, leaf):
    sources = {
        CORE: f"public func coreValue() -> Int {{ {core} }}\n",
        LEAF: f"import Core\nprint(coreValue() + {leaf})\n",
    }
    for path, source in sources.items():
        destination = root / path
        if not destination.exists() or destination.read_text() != source:
            destination.write_text(source)


def digest(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def run(argv, root, env, native):
    logs = Path(env["HOME"]) / "Library/Logs/Struo"
    before = set(logs.glob("*.log"))
    start = time.perf_counter_ns()
    result = subprocess.run(argv, cwd=root, env=env, capture_output=True)
    elapsed = time.perf_counter_ns() - start
    if native:
        return elapsed, result, []
    return elapsed, result, sorted(set(logs.glob("*.log")) - before)


def verify(root, expected, native):
    executables = [root / ".build/debug/Runner"] if native else [
        path for path in (root / ".struo/out").rglob("Runner")
        if path.is_file() and os.access(path, os.X_OK)
    ]
    if len(executables) != 1:
        raise RuntimeError(f"expected one built Runner, got {executables}")
    observed = subprocess.check_output([executables[0]], text=True).strip()
    if observed != str(expected):
        raise RuntimeError(f"{executables[0]} produced {observed}, expected {expected}")
    return observed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", type=Path, required=True)
    parser.add_argument("--after", type=Path)
    parser.add_argument("--native", action="store_true", help="Include SwiftPM's native build system")
    parser.add_argument("--skip-discovery", action="store_true", help="Skip cold read-only queries")
    parser.add_argument("--source-membership-controls", action="store_true",
                        help="Verify source addition and removal in a separate warm worktree")
    parser.add_argument("--rounds", type=int, default=20)
    parser.add_argument("--without-tracker", action="store_true")
    parser.add_argument("--output", type=Path, required=True)
    options = parser.parse_args()
    if options.rounds < 1:
        parser.error("--rounds must be positive")
    output = options.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    binaries = {"before": options.before.resolve()}
    if options.after:
        binaries["after"] = options.after.resolve()
    if options.native:
        binaries["swiftpm"] = None
    meta = {
        "rounds": options.rounds,
        "change_tracker_enabled": not options.without_tracker,
        "binaries_sha256": {name: digest(binary) for name, binary in binaries.items() if binary},
        "harness_sha256": digest(Path(__file__)),
        "fixture_manifest_sha256": hashlib.sha256(MANIFEST.encode()).hexdigest(),
        "environment": {name: os.environ[name] for name in
                        ("DEVELOPER_DIR", "SDKROOT", "STRUO_LOG", "RUST_LOG") if name in os.environ},
        "swift": subprocess.check_output(["xcrun", "swift", "--version"], text=True),
        "xcode": subprocess.check_output(["xcodebuild", "-version"], text=True),
        "system": subprocess.check_output(["sw_vers"], text=True),
        "machine": os.uname().machine,
        "cpus": os.cpu_count(),
    }
    (output / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    scenarios = ("no-op", "leaf", "core")
    if not options.skip_discovery:
        scenarios = ("discovery", *scenarios)
    worktrees = (*scenarios, "clean")
    if options.source_membership_controls:
        worktrees += ("membership",)
    envs = {}
    for mode in binaries:
        for scenario in worktrees:
            base = output / "work" / mode / scenario
            write_fixture(base / "project")
            (base / "home").mkdir()
            envs[mode, scenario] = dict(
                os.environ,
                HOME=str(base / "home"),
                XDG_CACHE_HOME=str(base / "cache"),
                XDG_CONFIG_HOME=str(base / "config"),
                XDG_STATE_HOME=str(base / "state"),
                STRUO_CACHE_PROVIDER="local",
                STRUO_CHANGE_TRACKER="0" if options.without_tracker or scenario == "discovery" else "1",
            )
            envs[mode, scenario].pop("SWIFTPM_BUILD_DIR", None)

    rows = []

    def measure(mode, scenario, round_number, seed=False, control=None):
        root = output / "work" / mode / scenario / "project"
        core = 10 + (round_number if scenario == "core" and not seed else 0)
        leaf = 2 + (round_number if scenario == "leaf" and not seed else 0)
        feature = root / "Sources/Runner/Feature.swift"
        if control == "membership_seed":
            (root / LEAF).write_text("import Core\nfunc featureValue<T>(_ value: T) -> Int { 0 }\n"
                                     "print(coreValue() + 2 + featureValue(1))\n")
        elif control == "source_add":
            feature.write_text("func featureValue(_ value: Int) -> Int { 37 }\n")
        elif control == "source_remove":
            feature.unlink()
        else:
            write_values(root, core, leaf)
        expected = core + leaf + (37 if control == "source_add" else 0)
        native = mode == "swiftpm"
        discovery = scenario == "discovery"
        state = root / (".build" if native else ".struo")
        if discovery and not seed and state.exists():
            shutil.rmtree(state)
        if native:
            args = ["xcrun", "swift", "package", "describe", "--type", "json"] if discovery else [
                "xcrun", "swift", "build", "--build-system", "native", "--jobs", "8", "--product", "Runner"]
        else:
            args = [binaries[mode], "--format", "json", *(
                ["query", "graph-fingerprint", "--no-sources"] if discovery else ["build", "swift_package"])]
        ns, result, logs = run(args, root, envs[mode, scenario], native)
        artifact = f"{mode}-{control}" if control else f"{mode}-{scenario}-{round_number:02d}"
        row = {"scenario": scenario, "round": round_number, "mode": mode, "seed": seed,
               "wall_ns": ns, "exit_status": result.returncode, "verified_value": None, "log": None}
        if control:
            row["control"] = control
        if not discovery:
            row["expected_value"] = str(expected)
        try:
            if len(logs) > 1:
                command = "query graph-fingerprint" if discovery else "build"
                logs = [path for path in logs if any(
                    json.loads(line).get("fields", {}).get("command") == command
                    for line in path.read_text().splitlines()
                )]
            if len(logs) == 1:
                (output / "logs").mkdir(exist_ok=True)
                log_name = f"logs/{artifact}.log"
                shutil.copyfile(logs[0], output / log_name)
                row["log"] = log_name
            if result.returncode:
                raise RuntimeError(f"{root}: {result.stdout.decode(errors='replace')}\n{result.stderr.decode(errors='replace')}")
            if not native and len(logs) != 1:
                raise RuntimeError(f"expected one session log, got {logs}")
            if not discovery:
                row["verified_value"] = verify(root, expected, native)
            elif native:
                targets = {target["name"]: target for target in json.loads(result.stdout)["targets"]}
                if set(targets) != {"Core", "Runner"} or targets["Runner"].get("target_dependencies") != ["Core"]:
                    raise RuntimeError(f"unexpected SwiftPM discovery graph {targets}")
                row["verified_value"] = sorted(targets)
            else:
                row["verified_value"] = json.loads(result.stdout)["digest"]
        except (RuntimeError, ValueError, KeyError, OSError, subprocess.CalledProcessError) as error:
            row["error"] = str(error)
            row["stderr"] = result.stderr.decode(errors="replace")
            raise
        finally:
            with (output / ("controls.jsonl" if control else "samples.jsonl")).open("a") as samples:
                samples.write(json.dumps(row) + "\n")
        if not control:
            rows.append(row)
        print(f"{artifact}: {ns / 1e9:.4f} s", flush=True)
        return row["verified_value"]

    for scenario in scenarios:
        modes = list(binaries)
        for mode in modes:
            measure(mode, scenario, 0, seed=True)
        for number in range(1, options.rounds + 1):
            offset = (number - 1) % len(modes)
            order = modes[offset:] + modes[:offset]
            if ((number - 1) // len(modes)) % 2 and len(modes) > 2:
                order.reverse()
            for mode in order:
                measure(mode, scenario, number)
    if not options.skip_discovery:
        digests = {row["verified_value"] for row in rows
                   if row["scenario"] == "discovery" and row["mode"] != "swiftpm"}
        if len(digests) != 1:
            raise RuntimeError(f"Struo discovery results changed: {digests}")
        for mode, binary in binaries.items():
            if binary is None:
                continue
            root = output / "work" / mode / "discovery" / "project"
            targets = json.loads(subprocess.check_output(
                [binary, "--format", "json", "query", "targets"],
                cwd=root, env=envs[mode, "discovery"],
            ))
            (output / f"{mode}-resolved-targets.json").write_text(json.dumps(targets, indent=2) + "\n")
            edges = {target["id"]: target["deps"] for target in targets}
            expected = {"swift_package": ["SwiftPackage_Orchestration_Runner"],
                        "SwiftPackage_Orchestration_Runner": ["SwiftPackage_Orchestration_Core"],
                        "SwiftPackage_Orchestration_Core": []}
            if any(edges.get(target) != deps for target, deps in expected.items()):
                raise RuntimeError(f"unexpected resolved Struo discovery graph {edges}")
    controls = {
        mode: {name: measure(mode, scenario, 0, seed=True, control=name)
               for scenario, name in (("leaf", "leaf_revert"), ("core", "core_revert"), ("clean", "clean"))}
        for mode in binaries
    }
    summary = {}
    for scenario in scenarios:
        summary[scenario] = {}
        for mode in binaries:
            samples = sorted(r["wall_ns"] / 1e9 for r in rows
                             if r["scenario"] == scenario and r["mode"] == mode and not r["seed"])
            summary[scenario][mode] = {"count": len(samples), "median_s": statistics.median(samples),
                                      "nearest_rank_p95_s": samples[math.ceil(0.95 * len(samples)) - 1],
                                      "maximum_s": samples[-1]}
    (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    failures = []
    if options.source_membership_controls:
        for mode in binaries:
            for name in ("membership_seed", "source_add", "source_remove"):
                try:
                    controls[mode][name] = measure(mode, "membership", 0, seed=name == "membership_seed", control=name)
                except (RuntimeError, ValueError, KeyError, OSError, subprocess.CalledProcessError) as error:
                    failures.append(f"{mode}/{name}: {error}")
                    break
    (output / "controls.json").write_text(json.dumps(controls, indent=2) + "\n")
    if failures:
        raise RuntimeError("source membership controls failed:\n" + "\n".join(failures))


if __name__ == "__main__":
    main()
