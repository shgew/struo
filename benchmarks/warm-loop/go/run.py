#!/usr/bin/env python3
import argparse
import hashlib
import json
import math
import os
import platform
import shutil
import statistics
import subprocess
import time
from pathlib import Path

REPOSITORY = "https://github.com/rakyll/hey.git"
REVISION = "af177063f85bd935c55f1f2ee59c2898d9654f82"
ORIGINAL = b"-c cannot be smaller than 1."
SCENARIOS = ("no-op", "warm-edit", "discovery-no-op", "discovery-edit")
GO_LIST_FIELDS = (
    "ImportPath,Name,Dir,Standard,DepOnly,ForTest,Module,Error,DepsErrors,"
    "GoFiles,CgoFiles,CFiles,CXXFiles,MFiles,HFiles,FFiles,SFiles,SwigFiles,"
    "SwigCXXFiles,SysoFiles,TestGoFiles,XTestGoFiles,EmbedFiles,TestEmbedFiles,"
    "XTestEmbedFiles,TestImports,XTestImports,Imports,IgnoredOtherFiles,"
    "CgoCFLAGS,CgoCPPFLAGS,CgoCXXFLAGS,CgoFFLAGS"
)


def setup(root, modern_vendor=False):
    subprocess.run(
        ["git", "clone", "-q", "--no-checkout", REPOSITORY, root], check=True
    )
    subprocess.run(
        ["git", "-C", root, "checkout", "-q", "--detach", REVISION], check=True
    )
    if modern_vendor:
        manifest = root / "go.mod"
        text = manifest.read_text()
        if text.count("\ngo 1.13\n") != 1:
            raise ValueError("pinned Go directive did not match")
        manifest.write_text(text.replace("\ngo 1.13\n", "\ngo 1.14\n"))
        vendor = root / "vendor" / "modules.txt"
        lines = vendor.read_text().splitlines(keepends=True)
        if sum(line.startswith("# ") for line in lines) != 2:
            raise ValueError("pinned vendor layout did not match")
        vendor.write_text(
            "".join(line + "## explicit\n" if line.startswith("# ") else line for line in lines)
        )
    return (root / "hey.go").read_bytes()


def edit(root, original, message):
    anchor = b'"' + ORIGINAL + b'"'
    if original.count(anchor) != 1:
        raise ValueError("pinned edit anchor must occur exactly once")
    source = original.replace(anchor, b'"' + message + b'"')
    (root / "hey.go").write_bytes(source)
    return hashlib.sha256(source).hexdigest()


def measure(command, root, env, evidence, name, trace=False, native=False, incomplete=False):
    prefix = evidence / name
    state = evidence / "state"
    session_dir = state / "struo" / "logs"
    caches = evidence.parent / "caches" / root.name
    prev = set(session_dir.glob("*.log"))
    argv = (
        [
            "timeout",
            "--kill-after=2s",
            "30s",
            "strace",
            "-qq",
            "-f",
            "-s",
            "512",
            "-e",
            "trace=execve,execveat",
            "-o",
            str(prefix) + ".execve",
            *command,
        ]
        if trace
        else command
    )
    with (
        prefix.with_suffix(".stdout").open("wb") as stdout,
        prefix.with_suffix(".stderr").open("wb") as stderr,
    ):
        runtime = caches / "run"
        runtime.mkdir(parents=True, exist_ok=True, mode=0o700)
        start = time.perf_counter_ns()
        result = subprocess.run(
            argv,
            check=False,
            cwd=root,
            env={
                **env,
                "XDG_STATE_HOME": str(state),
                "XDG_CACHE_HOME": str(caches / "xdg"),
                "XDG_CONFIG_HOME": str(caches / "config"),
                "XDG_RUNTIME_DIR": str(runtime),
                "GOCACHE": str(caches / "go-build"),
                "GOMODCACHE": str(caches / "go-mod"),
            },
            stdout=stdout,
            stderr=stderr,
        )
        elapsed = time.perf_counter_ns() - start
    sessions = []
    for path in sorted(set(session_dir.glob("*.log")) - prev):
        with path.open() as log:
            for line in log:
                fields = json.loads(line)["fields"]
                if fields.get("message") == "session started":
                    if fields["command"] != "__change-tracker":
                        sessions.append(path)
                    break
    if incomplete:
        stderr = prefix.with_suffix(".stderr").read_text()
        status_ok = result.returncode != 0 and any(
            json.loads(line).get("error", {}).get("code") == "deferred_graph_incomplete"
            for line in stderr.splitlines()
            if line.startswith('{"schema":"struo.error.v1"')
        )
    else:
        status_ok = result.returncode == 0
    expected_sessions = 0 if native else 1
    valid_sessions = (
        len(sessions) >= 1 if name.endswith("-settle-test") else len(sessions) == expected_sessions
    )
    if not valid_sessions or not status_ok:
        raise RuntimeError(
            f"{name}: exit {result.returncode}, {len(sessions)} session logs; see {prefix}"
        )
    for index, session in enumerate(sessions):
        suffix = ".log" if index == 0 else f"-{index}.log"
        session.rename(prefix.with_name(prefix.name + suffix))
    return {
        "ns": elapsed,
        "session": sessions[0].stem if sessions else None,
        "name": name,
        "argv": [str(arg) for arg in command],
    }


def verify(executable, message):
    result = subprocess.run(
        [executable, "-z", "1s", "-c", "0", "localhost"],
        check=False,
        capture_output=True,
        timeout=5,
    )
    line, _, _ = result.stderr.partition(b"\n")
    if result.returncode != 1 or line != message:
        raise RuntimeError(
            f"incorrect binary {executable}: exit {result.returncode}, {result.stderr[:120]!r}"
        )
    return line.decode()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "root",
        type=Path,
        help="new directory outside the repository for checkouts and results",
    )
    parser.add_argument("--before", required=True, type=Path)
    parser.add_argument("--after", type=Path)
    parser.add_argument(
        "--compare-public-graph", action="store_true",
        help="allow internal package probe records to differ between Struo seed graphs",
    )
    parser.add_argument(
        "--deferred", choices=["before", "after"], action="append", default=[],
        help="settle this binary's seeds; time the read-only stale-graph diagnostic after edits",
    )
    parser.add_argument(
        "--native", action="store_true", help="include a native Go control"
    )
    parser.add_argument("--runs", type=int, default=20)
    parser.add_argument(
        "--trace",
        action="store_true",
        help="trace one extra, untimed run of each scenario",
    )
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    if "after" in args.deferred and not args.after:
        parser.error("--deferred after requires --after")
    root = args.root.resolve()
    if root.exists():
        parser.error("root must not exist")
    evidence = root / "evidence"
    evidence.mkdir(parents=True)
    modes = {
        key: path.resolve(strict=True)
        for key, path in (("before", args.before), ("after", args.after))
        if path
    }
    if args.native:
        modes["native"] = None
    go = Path(shutil.which("go") or "go").resolve(strict=True)
    env = {
        **{name: os.environ[name] for name in ("HOME", "TMPDIR") if name in os.environ},
        "PATH": os.pathsep.join(
            [str(go.parent)]
            + [entry for entry in os.get_exec_path() if Path(entry).is_absolute()]
        ),
        "STRUO_CACHE_PROVIDER": "local",
        "STRUO_LOG": os.environ.get("STRUO_LOG", "info"),
        "GOENV": "off",
        "GOWORK": "off",
        "GOFLAGS": "",
        "GOTOOLCHAIN": "local",
        "CGO_ENABLED": "0",
        "GOPROXY": "off",
        "GOSUMDB": "off",
    }
    go_version = subprocess.check_output(
        [go, "version"], cwd=root, env=env, text=True
    ).strip()
    if not go_version.startswith("go version go1.27.3 "):
        raise RuntimeError(f"benchmark uses Go 1.27.3, got {go_version}")
    meta = {
        "repository": REPOSITORY,
        "revision": REVISION,
        "go": go_version,
        "go_path": str(go),
        "go_sha256": hashlib.file_digest(go.open("rb"), "sha256").hexdigest(),
        "platform": platform.platform(),
        "cpus": len(os.sched_getaffinity(0)),
        "runs": args.runs,
        "deferred_modes": args.deferred,
        "fixture_overlay": "go-1.14-explicit-vendor" if args.deferred else None,
        "tracker": env.get("STRUO_CHANGE_TRACKER", "default"),
        "log_level": env["STRUO_LOG"],
        "binaries": {
            key: {
                "path": str(path),
                "sha256": hashlib.file_digest(path.open("rb"), "sha256").hexdigest(),
            }
            for key, path in modes.items()
            if path
        },
    }
    (evidence / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    query = ["query", "targets"]
    workspaces = {}
    for mode, binary in modes.items():
        for scenario in ("build", "discovery"):
            workspace = root / f"{mode}-{scenario}"
            original = setup(workspace, modern_vendor=bool(args.deferred))
            if mode == "native":
                seed_name = f"{mode}-{scenario}-seed"
                exec_path = None
                command = [
                    go,
                    "list",
                    "-mod=vendor",
                    "-e",
                    "-deps",
                    "-test",
                    f"-json={GO_LIST_FIELDS}",
                    "./...",
                ]
                if scenario == "build":
                    exec_path = root / "native-hey"
                    command = [
                        go,
                        "build",
                        "-mod=vendor",
                        "-buildvcs=false",
                        "-trimpath",
                        "-o",
                        exec_path,
                        ".",
                    ]
                measure(command, workspace, env, evidence, seed_name, native=True)
                expected = None
                if exec_path:
                    verify(exec_path, ORIGINAL)
                else:
                    expected = (evidence / f"{seed_name}.stdout").read_bytes()
                    packages = json.loads(
                        b"[" + expected.strip().replace(b"\n}\n{", b"\n},\n{") + b"]"
                    )
                    if not any(
                        pkg["ImportPath"] == "github.com/rakyll/hey" for pkg in packages
                    ) or any(
                        pkg.get("Error") or pkg.get("DepsErrors") for pkg in packages
                    ):
                        raise RuntimeError(
                            "native discovery did not load the pinned healthy graph"
                        )
                workspaces[mode, scenario] = (
                    workspace,
                    original,
                    command,
                    exec_path,
                    expected,
                )
                continue
            base = [binary, "--format", "json"]
            targets = None
            target = "go_hey"
            if scenario == "discovery" or mode not in args.deferred:
                if mode in args.deferred:
                    for settle in (["build", "go"], ["test"]):
                        measure(
                            [*base, *settle], workspace, env, evidence,
                            f"{mode}-{scenario}-settle-{settle[0]}",
                        )
                seed_name = f"{mode}-{scenario}-seed-query"
                measure([*base, *query], workspace, env, evidence, seed_name)
                targets = json.loads((evidence / f"{seed_name}.stdout").read_bytes())
                [target] = [item["id"] for item in targets if item["kind"] == "go_binary"]
            exec_path = None
            command = [*base, *query]
            if scenario == "build":
                command = [*base, "build", target]
                measure(
                    command, workspace, env, evidence, f"{mode}-{scenario}-seed-build"
                )
                [exec_path] = [
                    path
                    for path in (workspace / ".struo" / "out" / target).iterdir()
                    if path.is_file() and os.access(path, os.X_OK)
                ]
                verify(exec_path, ORIGINAL)
            workspaces[mode, scenario] = (
                workspace,
                original,
                command,
                exec_path,
                targets,
            )
    if args.after and (("before" in args.deferred) == ("after" in args.deferred)):
        for scenario in ("build", "discovery"):
            before = workspaces["before", scenario][4]
            after = workspaces["after", scenario][4]
            if args.compare_public_graph and before is not None and after is not None:
                before = [record for record in before if record["kind"] != "go_package_probe"]
                after = [record for record in after if record["kind"] != "go_package_probe"]
            if before != after:
                raise RuntimeError(
                    f"before and after disagree on the initial {scenario} graph"
                )
    rows = []
    with (evidence / "samples.jsonl").open("w") as samples:
        for trace in [False, True] if args.trace else [False]:
            for scenario in SCENARIOS:
                for index in [args.runs] if trace else range(args.runs):
                    keys = list(modes)
                    offset = index // 2 % len(keys)
                    order = (keys[offset:] + keys[:offset])[
                        :: 1 if index % 2 == 0 else -1
                    ]
                    message = ORIGINAL + f" sample-{index:03d}".encode()
                    for mode in order:
                        workspace, original, command, executable, targets = workspaces[
                            mode,
                            "discovery"
                            if scenario.startswith("discovery")
                            else "build",
                        ]
                        edited = scenario.endswith("edit")
                        if trace and not edited:
                            (workspace / "hey.go").write_bytes(original)
                            measure(
                                command,
                                workspace,
                                env,
                                evidence,
                                f"{scenario}-{mode}-trace-seed",
                                native=mode == "native",
                            )
                        source = (
                            edit(workspace, original, message)
                            if edited
                            else hashlib.sha256(original).hexdigest()
                        )
                        name = f"{scenario}-{index:03d}-{mode}" + (
                            "-traced" if trace else ""
                        )
                        incomplete = mode in args.deferred and scenario == "discovery-edit"
                        row = measure(
                            command,
                            workspace,
                            env,
                            evidence,
                            name,
                            trace,
                            native=mode == "native",
                            incomplete=incomplete,
                        )
                        if executable:
                            row["verified_stderr_line"] = verify(
                                executable, message if edited else ORIGINAL
                            )
                        elif incomplete:
                            row["verified_diagnostic"] = "deferred_graph_incomplete"
                        else:
                            actual = (evidence / f"{name}.stdout").read_bytes()
                            if (
                                actual if mode == "native" else json.loads(actual)
                            ) != targets:
                                raise RuntimeError(
                                    f"graph changed after a body-only edit in {name}"
                                )
                        row.update(
                            mode=mode,
                            scenario=scenario,
                            index=index,
                            order=order,
                            traced=trace,
                            source_sha256=source,
                        )
                        samples.write(json.dumps(row) + "\n")
                        samples.flush()
                        if not trace:
                            rows.append(row)
    summary = {}
    for scenario in SCENARIOS:
        summary[scenario] = {}
        for mode in modes:
            values = sorted(
                row["ns"] / 1e9
                for row in rows
                if row["scenario"] == scenario and row["mode"] == mode
            )
            summary[scenario][mode] = {
                "median_s": statistics.median(values),
                "exploratory_p95_s": values[math.ceil(0.95 * len(values)) - 1],
                "min_s": values[0],
                "max_s": values[-1],
            }
    result = json.dumps(summary, indent=2) + "\n"
    (evidence / "summary.json").write_text(result)
    print(result, end="")


if __name__ == "__main__":
    main()
