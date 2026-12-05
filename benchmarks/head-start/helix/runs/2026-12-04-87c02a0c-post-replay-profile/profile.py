"""Separate warm-leaf CPU diagnostics for the pinned compact-cache executable."""
import datetime
import gzip
import importlib.util
import json
from pathlib import Path
import re
import resource
import shutil
import subprocess
import time

OUT = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("original_driver", OUT / "original-driver.py")
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)
driver.OUT = OUT
driver.BINARY = driver.STATE / "struo-post-replay"
driver.STRUO[3] = str(driver.BINARY)
PERF = "/usr/lib/linux-tools-6.8.0-151/perf"
PROFILES = Path("/dev/shm/struo-post-replay-profiles")
RESTORE = ["/usr/bin/env", "-u", "DEBUGINFOD_URLS", "-u", "PERF_BUILDID_DIR", "-u", "PREFIX", "PATH=" + driver.ENV["PATH"]]


def perf(argv, path):
    return [PERF, "record", "--clockid", "mono", "-e", "cpu-clock:u", "-F", "499",
            "--call-graph", "dwarf,65528", "-o", str(path), "--"] + RESTORE + argv


def preflight():
    assert all(key not in driver.ENV for key in ["DEBUGINFOD_URLS", "PERF_BUILDID_DIR", "PREFIX"])
    script = """import json,os,time
start=time.monotonic()
real=time.time()
cpu=time.thread_time()
while time.thread_time()-cpu < .2: pass
print(json.dumps(dict(environment=dict(os.environ),pid=os.getpid(),start=start,end=time.monotonic(),realtime=real)))
"""
    probe = ["/usr/bin/python3", "-c", script]
    plain = json.loads(subprocess.check_output(probe, env=driver.ENV))
    data = PROFILES / "preflight.data"
    wrapped = json.loads(subprocess.check_output(perf(probe, data), env=driver.ENV, stderr=subprocess.DEVNULL))
    same = plain.pop("environment") == wrapped.pop("environment")
    exported = subprocess.check_output([PERF, "script", "--ns", "-F", "pid,time,event", "-i", str(data)], stderr=subprocess.DEVNULL).decode()
    stamps = [float(match[2]) for match in re.finditer(r"(?m)^\s*(\d+)\s+([\d.]+): cpu-clock:u:", exported)
              if int(match[1]) == wrapped["pid"]]
    aligned = len(stamps) >= 10 and min(stamps) >= wrapped["start"] - .2 and max(stamps) <= wrapped["end"] + .1
    driver.save_json(OUT / "preflight.json", dict(full_child_environment_equal=same,
        clockid="CLOCK_MONOTONIC", child_clock=wrapped, samples=len(stamps),
        sample_min=min(stamps) if stamps else None, sample_max=max(stamps) if stamps else None,
        perf_matches_python_monotonic=aligned, restored=["PATH", "DEBUGINFOD_URLS", "PERF_BUILDID_DIR", "PREFIX"]))
    assert same and aligned, "Profiler environment or monotonic-clock precondition failed"


def measure(scenario, round_, tool, order, profiled):
    for path in [driver.STATE, driver.STATE / "cache/struo"]:
        assert shutil.disk_usage(path).free > 800 * 1024**2, f"Disk safety stop: {path}"
    native, struo = list(driver.NATIVE), list(driver.STRUO)
    stem = f"{scenario}-{round_}-{tool}"
    command = (native + ["--timings"] if profiled else native) if tool == "cargo" else struo
    if profiled:
        command = perf(command, PROFILES / f"{stem}.data")
    driver.NATIVE, driver.STRUO = (command, struo) if tool == "cargo" else (native, command)
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    clock = dict(monotonic=time.monotonic(), realtime=time.time())
    try:
        outputs = driver.measure(scenario, round_, tool, order)
    finally:
        end = resource.getrusage(resource.RUSAGE_CHILDREN)
        clock.update(monotonic_end=time.monotonic(), realtime_end=time.time())
        driver.save_json(OUT / f"{stem}-clock.json", clock)
        driver.save_json(OUT / f"{stem}-resources.json", dict(
            children_user_seconds=end.ru_utime-usage.ru_utime,
            children_system_seconds=end.ru_stime-usage.ru_stime,
            scope="Wrapper child CPU including perf and artifact checks, not isolated compiler CPU or peak tree memory"))
        driver.NATIVE, driver.STRUO = native, struo
    if tool == "struo":
        sample = driver.SAMPLES[-1]
        matches = []
        for path in (driver.STATE / "logs/struo/logs").glob("*.log"):
            with path.open() as file:
                start = next((row for row in map(json.loads, file) if row.get("fields", {}).get("message") == "session started"), None)
            if start and start["fields"].get("command") == "build":
                stamp = datetime.datetime.fromisoformat(start["timestamp"].replace("Z", "+00:00")).timestamp()
                if sample["started"] <= stamp <= sample["started"] + sample["seconds"]:
                    matches.append(path)
        assert len(matches) == 1
        rows = [json.loads(line) for line in matches[0].read_text().splitlines()]
        (OUT / "raw" / f"{stem}.log.gz").write_bytes(gzip.compress(matches[0].read_bytes()))
        messages = [row["fields"].get("message") for row in rows]
        driver.save_json(OUT / f"{stem}-state.json", dict(
            settled_reuse=messages.count("reused the settled graph"),
            derived_reuse=messages.count("reused the derived graph"),
            expansions=messages.count("expanded deferred graph"),
            commands=messages.count("spawning local command"),
            environment_unchanged=all(row["fields"].get("changed_environment", "[]") == "[]" for row in rows)))
    if tool == "cargo" and profiled:
        shutil.copy2(driver.STATE / "native-isolated/cargo-timings/cargo-timing.html", OUT / f"{stem}-timing.html")
    return outputs


def pair(scenario, round_, profiled):
    order = ["cargo", "struo"] if round_ % 2 else ["struo", "cargo"]
    outputs = [measure(scenario, round_, tool, i+1, profiled) for i, tool in enumerate(order)]
    assert outputs[0] == outputs[1]


def main():
    assert not (OUT / "samples.jsonl").exists()
    pins = json.loads((OUT / "pins.json").read_text())
    assert driver.digest(driver.BINARY) == pins["candidate"]
    assert all(driver.digest(driver.REPO / path) == sha for path, sha in pins["source_hashes"].items())
    assert driver.execute(["git", "rev-parse", "HEAD"]).decode().strip() == driver.HELIX
    assert not driver.execute(["git", "diff", "--", "helix-term/src", "helix-core/src"])
    assert not (driver.WORK / "target").exists()
    assert (driver.WORK / "struo.toml").read_text() == '[local_execution_state]\nenabled = true\nmax_size = "2GiB"\n'
    PROFILES.mkdir()
    (OUT / "raw").mkdir()
    preflight()
    previous = OUT.parent / "2026-12-04-87c02a0c-post-replay/candidate-rerun"
    (OUT / "unprofiled").mkdir()
    for i in range(1, 21):
        for suffix in ["struo.log.gz", "struo.json", "cargo.json"]:
            shutil.copy2(previous / "raw" / f"leaf-{i}-{suffix}", OUT / "unprofiled")
    driver.save_json(OUT / "meta.json", dict(
        measured_at_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
        binary_sha256=pins["candidate"], source_patch_sha256=driver.digest(OUT / "source.patch"),
        harness_sha256={name: driver.digest(OUT / name) for name in ["profile.py", "original-driver.py"]},
        profiler="cpu-clock:u 499Hz, CLOCK_MONOTONIC, inherited children, DWARF65528 bytes; Cargo --timings; raw captures in /dev/shm, not the active CAS",
        perf_version=subprocess.check_output([PERF, "--version"]).decode().strip(),
        scope="Four alternating novel leaf pairs, independent warm native/Struo states; diagnostics separate from previous20 unprofiled pairs; misses retained and classified; fewer captures bound disk and memory use",
        raw_profiles="Local only; export symbolic stacks, not raw stack-memory captures",
        conditions="No competing compilation/render/profile; unchanged source/binary/toolchain pins, native incremental defaults, local cache only, dependencies prefetched, OS cache unflushed; original acquisition/seed not repeated"))
    leaf = driver.WORK / "helix-term/src/commands.rs"
    original = leaf.read_bytes()
    try:
        pair("prime", 1, False)
        for i in range(1, 5):
            with leaf.open("ab") as file:
                file.write(f"\n// post-replay-profile-20261204-novel-{i}\n".encode())
            (OUT / "raw" / f"leaf-{i}.patch").write_bytes(driver.execute(["git", "diff", "HEAD", "--binary"]))
            pair("leaf", i, True)
        leaf.write_bytes(original)
        pair("revert", 1, False)
        assert driver.digest(driver.BINARY) == pins["candidate"]
        assert all(driver.digest(driver.REPO / path) == sha for path, sha in pins["source_hashes"].items())
        driver.save_json(OUT / "validation.json", dict(builds=len(driver.SAMPLES), output_pairs_match=True,
            source_restored=True, binary_unchanged=True, source_hashes_unchanged=True))
    finally:
        leaf.write_bytes(original)
        driver.summarize()


if __name__ == "__main__":
    main()
