#!/usr/bin/env python3
"""Compare Struo binaries and native Nx on independent live checkouts."""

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


HERE = Path(__file__).resolve().parent
BUILD = ["build", "app__build"]
PROJECTS = 40


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def fixture(root):
    root.mkdir()
    shutil.copy(HERE / "package.json", root)
    shutil.copy(HERE / "package-lock.json", root)
    write_json(root / "nx.json", {"defaultBase": "main"})
    (root / ".gitignore").write_text("/node_modules/\n/.nx/\n/.struo/\n/dist/\n")
    for project in ["app", *(f"lib{i:02d}" for i in range(PROJECTS))]:
        directory = root / "projects" / project
        directory.mkdir(parents=True)
        targets = {
            task: {
                "executor": "nx:run-commands",
                "cache": True,
                "outputs": [f"{{workspaceRoot}}/dist/{project}/{task}.txt"],
                "options": {
                    "command": (
                        f"mkdir -p dist/{project} && "
                        f"cat projects/{project}/value.txt > dist/{project}/{task}.txt"
                    ),
                },
            }
            for task in ("build", "test", "lint", "lint-ci", "generate", "package")
        }
        if project == "app":
            targets["build"]["dependsOn"] = ["lib00:build"]
            targets["build"]["inputs"] = ["default", {"dependentTasksOutputFiles": "**/build.txt"}]
            targets["build"]["options"]["command"] = (
                "mkdir -p dist/app && cat dist/lib00/build.txt > dist/app/build.txt"
            )
        write_json(directory / "project.json", {
            "name": project,
            "projectType": "application" if project == "app" else "library",
            "targets": targets,
        })
        (directory / "value.txt").write_text("0\n")


def execute(argv, root, env, logfile):
    with logfile.open("wb") as log:
        start = time.perf_counter_ns()
        result = subprocess.run(argv, cwd=root, env=env, stdout=log, stderr=subprocess.STDOUT)
        seconds = (time.perf_counter_ns() - start) / 1e9
    if result.returncode:
        raise RuntimeError(f"{argv} exited {result.returncode}; see {logfile}")
    return seconds


def metrics(samples):
    return {
        "median_s": statistics.median(samples),
        "exploratory_p95_s": sorted(samples)[math.ceil(len(samples) * .95) - 1],
        "max_s": max(samples),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", required=True, type=Path)
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--native", action="store_true", help="Include native Nx task execution with its local cache")
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--pairs", type=int, default=20)
    parser.add_argument("--trace", action="store_true", help="Trace an extra semantic edit; exclude it from timings")
    args = parser.parse_args()
    if args.pairs < 1 or (args.pairs < 2 and args.candidate):
        parser.error("provide at least two pairs for a comparison")
    node = subprocess.check_output(["node", "--version"], text=True).strip()
    npm = subprocess.check_output(["npm", "--version"], text=True).strip()
    if (node, npm) != ("v26.10.0", "11.19.1"):
        parser.error(f"expected Node v26.10.0 and npm 11.19.1, got {node} / {npm}")
    output = args.output.resolve()
    output.mkdir(parents=True)
    raw = output / "raw"
    raw.mkdir()
    binaries = {name: path.resolve() for name, path in vars(args).items()
                if name in ("baseline", "candidate") and path}
    settings = {
        "CI": "1", "NX_DAEMON": "false", "NX_NO_CLOUD": "true", "NX_TUI": "false",
        "NO_COLOR": "1", "STRUO_CACHE_PROVIDER": "local", "STRUO_CHANGE_TRACKER": "0",
        "STRUO_ANALYSIS_MEMO": "1", "STRUO_TARGET_OUTCOMES": "1", "STRUO_LOG": "debug",
    }
    write_json(output / "meta.json", {
        "binaries": {name: {"sha256": hashlib.file_digest(path.open("rb"), "sha256").hexdigest(),
                            "version": subprocess.check_output([path, "--version"], text=True).strip()}
                     for name, path in binaries.items()},
        "fixture_projects": PROJECTS + 1, "node": node, "npm": npm, "nx": "22.6.5",
        "pairs": args.pairs, "cpu_count": os.cpu_count(), "system": list(os.uname()),
        "environment": settings,
    })
    names = list(binaries) + (["native"] if args.native else [])
    workspaces = output / "workspaces"
    workspaces.mkdir()
    envs = {}
    for name in names:
        root = workspaces / name
        fixture(root)
        for directory in ("cache", "data", "state"):
            (workspaces / f"{name}-{directory}").mkdir()
        env = {
            **{key: os.environ[key] for key in ("PATH", "HOME", "TMPDIR") if key in os.environ},
            **settings,
            "XDG_CACHE_HOME": str(workspaces / f"{name}-cache"),
            "XDG_DATA_HOME": str(workspaces / f"{name}-data"),
            "XDG_STATE_HOME": str(workspaces / f"{name}-state"),
        }
        envs[name] = env
        execute(["npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"], root, env, raw / f"{name}-install.log")

    def run(name, phase, edit, trace=False):
        root = workspaces / name
        sessions = workspaces / f"{name}-state" / "struo" / "logs"
        previous_sessions = set(sessions.glob("*.log"))
        if phase != "noop":
            (root / "projects/lib00/value.txt").write_text(f"{edit}\n")
        argv = (["node", "node_modules/nx/bin/nx.js", "run", "app:build", "--parallel=1"]
                if name == "native" else [binaries[name], "--format", "json", *BUILD])
        label = f"{name}-{phase}-{edit:02d}"
        if trace:
            argv = ["strace", "-f", "-e", "trace=execve", "-o", raw / f"{label}.execve", *argv]
        logfile = raw / f"{label}.log"
        seconds = execute(argv, root, envs[name], logfile)
        log = logfile.read_text()
        if name == "native":
            cached = log.count("[local cache]")
            if cached != (2 if phase == "noop" else 0):
                raise RuntimeError(f"{label}: unexpected native cache status; see {logfile}")
        else:
            expected = "hit" if phase == "noop" else "miss"
            if json.loads(log)["cache"] != expected:
                raise RuntimeError(f"{label}: unexpected Struo root cache status; see {logfile}")
            session, = set(sessions.glob("*.log")) - previous_sessions
            actions = {}
            for line in session.read_text().splitlines():
                fields = json.loads(line)["fields"]
                if fields.get("message") == "completed cacheable declared graph action":
                    actions[fields["identifier"]] = fields["cache"]
            for task in ("lib00__build", "app__build"):
                if actions.get(f"{task}:nx-run-commands") != expected:
                    raise RuntimeError(f"{label}: unexpected {task} action cache status; see {session}")
        for project in ("lib00", "app"):
            actual = (root / f"dist/{project}/build.txt").read_text()
            if actual != f"{edit}\n":
                raise RuntimeError(f"{label}: stale {project} output: {actual!r}")
        return {"variant": name, "phase": phase, "edit": edit, "seconds": seconds}

    samples = []
    for name in names:
        samples.append(run(name, "seed", 0))
    for edit in range(1, args.pairs + 1):
        offset = (edit - 1) % len(names)
        order = names[offset:] + names[:offset]
        for name in order:
            samples.append(run(name, "edit", edit))
        for name in order[::-1]:
            samples.append(run(name, "noop", edit))
        write_json(output / "samples.json", samples)
    if args.trace:
        for name in names:
            run(name, "trace", args.pairs + 1, trace=True)
    write_json(output / "summary.json", {
        name: {phase: metrics([row["seconds"] for row in samples
                               if row["phase"] == phase and row["variant"] == name])
               for phase in ("edit", "noop")}
        for name in names
    })
    for name in names:
        logs = workspaces / f"{name}-state" / "struo" / "logs"
        if logs.exists():
            shutil.copytree(logs, raw / f"{name}-sessions")


if __name__ == "__main__":
    main()
