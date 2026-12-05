#!/usr/bin/env python3
"""Profile the pinned directory-reuse build without changing its workload."""
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import time

OUT = Path(__file__).resolve().parent
PREVIOUS = OUT.parent / "2026-12-03-87c02a0c-directory-reuse"
spec = importlib.util.spec_from_file_location("original_driver", PREVIOUS / "original-driver.py")
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)
driver.OUT = OUT
BINARY = Path("/home/user/helix-benchmark-state/struo-directory-reuse")
PERF = "/usr/lib/linux-tools-6.8.0-151/perf"
PROFILES = driver.ROOT / ".amp/in/helix-remaining-profile"


def main():
    assert not (OUT / "samples.jsonl").exists()
    assert driver.digest(BINARY) == "7382fad09226547cb169528e0db01fdfde8f65a5e0bac317c984fba0889b0fe3"
    (OUT / "raw").mkdir()
    PROFILES.mkdir(exist_ok=True)
    shutil.copy2(PREVIOUS / "original-driver.py", OUT / "original-driver.py")
    shutil.copy2(PREVIOUS / "source.patch", OUT / "source.patch")
    driver.save("meta.json", dict(
        prior_metadata=json.loads((PREVIOUS / "meta.json").read_text()),
        binary_sha256=driver.digest(BINARY), driver_sha256=driver.digest(OUT / "original-driver.py"),
        source_patch_sha256=driver.digest(OUT / "source.patch"),
        method="Separate diagnostic replays, one per scenario/tool, not benchmark statistics",
        profiler="cpu-clock:u 99 Hz, DWARF 8192-byte stacks, inherited child processes",
        excluded="Preparation and report generation; raw stack memory retained locally only"))
    original = list(driver.STRUO)
    original[3] = str(BINARY)
    for scenario in ["fresh", "leaf", "core"]:
        driver.fresh(scenario, 1)
        data = PROFILES / f"{scenario}.data"
        driver.STRUO = [PERF, "record", "-e", "cpu-clock:u", "-F", "99",
                        "--call-graph", "dwarf,8192", "-o", str(data), "--"] + original
        driver.save(f"{scenario}-clock.json", dict(
            realtime=time.time(), monotonic=time.monotonic()))
        outputs = driver.measure(scenario, 1, "struo")
        for name, flags in [("self", ["--no-children"]), ("inclusive", ["--children"])]:
            with (OUT / f"{scenario}-perf-{name}.txt").open("wb") as file:
                subprocess.run([PERF, "report", "-i", str(data), "--stdio",
                                "--percent-limit", "0.2", "--sort", "comm,dso,symbol",
                                "--call-graph", "none"] + flags,
                               stdout=file, stderr=subprocess.STDOUT, check=True)
        if scenario != "fresh":
            driver.fresh(scenario, 1)
            driver.NATIVE = list(driver.NATIVE) + (["--timings"] if "--timings" not in driver.NATIVE else [])
            native_outputs = driver.measure(scenario, 1, "cargo")
            assert outputs == native_outputs
            timing = driver.STATE / "native-target/cargo-timings/cargo-timing.html"
            shutil.copy2(timing, OUT / f"{scenario}-cargo-timing.html")
    assert driver.digest(BINARY) == "7382fad09226547cb169528e0db01fdfde8f65a5e0bac317c984fba0889b0fe3"
    driver.save("validation.json", dict(output_pairs_match=True, binary_unchanged=True,
                                       observations=len(driver.SAMPLES)))


if __name__ == "__main__":
    main()
