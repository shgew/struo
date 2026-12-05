#!/usr/bin/env python3
"""Collect separate warm-leaf diagnostics without changing product code."""
import gzip
import importlib.util
import json
from pathlib import Path
import resource
import shutil
import subprocess
import time

OUT = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("warm_driver", OUT / "warm-driver.py")
warm = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(warm)
driver = warm.driver
PERF = "/usr/lib/linux-tools-6.8.0-151/perf"
PROFILES = driver.STATE / "graph-loading-profiles"
RESTORE_ENV = ["/usr/bin/env", "-u", "DEBUGINFOD_URLS", "-u", "PERF_BUILDID_DIR", "-u", "PREFIX", "PATH=" + driver.ENV["PATH"]]


def pair(scenario, round_, profiled):
    outputs = []
    native, struo = list(driver.NATIVE), list(driver.STRUO)
    order = ["cargo", "struo"] if round_ % 2 else ["struo", "cargo"]
    for index, tool in enumerate(order):
        stem = f"{scenario}-{round_}-{tool}"
        command = native + ["--timings"] if tool == "cargo" and profiled else (native if tool == "cargo" else struo)
        if profiled:
            data = PROFILES / f"{stem}.data"
            command = [PERF, "record", "-e", "cpu-clock:u", "-F", "499", "--call-graph", "dwarf,16384",
                       "-o", str(data), "--"] + RESTORE_ENV + command
        driver.NATIVE, driver.STRUO = (command, struo) if tool == "cargo" else (native, command)
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        driver.save_json(OUT / f"{stem}-clock.json", dict(realtime=time.time(), monotonic=time.monotonic()))
        outputs.append(warm.measure(scenario, round_, tool, index + 1))
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        driver.save_json(OUT / f"{stem}-resources.json", dict(
            children_user_seconds=after.ru_utime - before.ru_utime,
            children_system_seconds=after.ru_stime - before.ru_stime,
            scope="Wrapper children, including perf and post-build executable checks; not isolated compiler CPU or peak process-tree memory"))
        if tool == "struo" and profiled:
            rows = [json.loads(line) for line in gzip.open(OUT / "raw" / f"{stem}.log.gz", "rt")]
            messages = [row["fields"].get("message") for row in rows]
            assert messages.count("reused the settled graph") == 1
            assert "expanded deferred graph" not in messages
            assert messages.count("spawning local command") == 4
            assert all(row["fields"].get("changed_environment", "[]") == "[]" for row in rows)
        if tool == "cargo" and profiled:
            shutil.copy2(driver.STATE / "native-isolated/cargo-timings/cargo-timing.html", OUT / f"{stem}-timing.html")
    driver.NATIVE, driver.STRUO = native, struo
    assert outputs[0] == outputs[1]


def main():
    assert not (OUT / "samples.jsonl").exists()
    assert driver.digest(driver.BINARY) == warm.SHA256
    pinned = json.loads((OUT / "warm-metadata.json").read_text())
    source_hashes = pinned["source_hashes"]
    assert all(driver.digest(driver.REPO / path) == sha for path, sha in source_hashes.items())
    assert driver.execute(["git", "rev-parse", "HEAD"]).decode().strip() == driver.HELIX
    assert not driver.execute(["git", "diff", "--", "helix-term/src", "helix-core/src"])
    (OUT / "raw").mkdir()
    assert all(key not in driver.ENV for key in ["DEBUGINFOD_URLS", "PERF_BUILDID_DIR", "PREFIX"])
    probe = ["/usr/bin/python3", "-c", "import os,json;print(json.dumps(dict(os.environ)))"]
    plain = json.loads(subprocess.check_output(probe, env=driver.ENV))
    wrapped = json.loads(subprocess.check_output(
        [PERF, "record", "-e", "cpu-clock:u", "-o", str(PROFILES / "environment-check.data"), "--"] + RESTORE_ENV + probe,
        env=driver.ENV, stderr=subprocess.DEVNULL))
    assert plain == wrapped, "Profiler changed the child environment"
    driver.save_json(OUT / "environment-check.json", dict(full_child_environment_equal=True,
                                                        restored=["PATH", "DEBUGINFOD_URLS", "PERF_BUILDID_DIR", "PREFIX"]))
    previous = OUT.parent / "2026-12-04-87c02a0c-complete-inputs/candidate"
    (OUT / "unprofiled").mkdir()
    for round_ in range(1, 21):
        for suffix in ("struo.log.gz", "struo.json", "cargo.json"):
            shutil.copy2(previous / "raw" / f"leaf-{round_}-{suffix}", OUT / "unprofiled")
    driver.save_json(OUT / "meta.json", dict(
        binary_sha256=warm.SHA256, source_patch_sha256=driver.digest(OUT / "source.patch"),
        driver_sha256={name: driver.digest(OUT / name) for name in ["profile.py", "warm-driver.py", "original-driver.py"]},
        warm_metadata=json.loads((OUT / "warm-metadata.json").read_text()),
        profiler="cpu-clock:u at499Hz, inherited children, DWARF16384-byte stacks; Cargo --timings",
        perf_version=subprocess.check_output([PERF, "--version"]).decode().strip(),
        method="Five cumulative novel leaf-edit pairs, alternate order, same warm state and environment; separate instrumented diagnostics, not new benchmark statistics",
        raw_profiles="Retained locally only; symbolic stacks and reports are exported without raw stack-memory captures"))
    leaf = driver.WORK / "helix-term/src/commands.rs"
    original = leaf.read_bytes()
    try:
        pair("prime", 1, False)
        for round_ in range(1, 6):
            with leaf.open("ab") as file:
                file.write(f"\n// complete-inputs-graph-loading-profile-leaf-novel-{round_}\n".encode())
            (OUT / "raw" / f"leaf-{round_}.patch").write_bytes(driver.execute(["git", "diff", "HEAD", "--binary"]))
            pair("leaf", round_, True)
        leaf.write_bytes(original)
        pair("revert", 1, False)
        assert driver.digest(driver.BINARY) == warm.SHA256
        assert all(driver.digest(driver.REPO / path) == sha for path, sha in source_hashes.items())
        assert not driver.execute(["git", "diff", "--", "helix-term/src", "helix-core/src"])
        driver.save_json(OUT / "validation.json", dict(builds=len(driver.SAMPLES), output_pairs_match=True,
                                                      source_restored=True, binary_unchanged=True))
    finally:
        leaf.write_bytes(original)
        driver.summarize()


if __name__ == "__main__":
    main()
