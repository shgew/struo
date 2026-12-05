#!/usr/bin/env python3
"""Retain the interrupted attempt and classify all additional diagnostic pairs."""
import gzip
import importlib.util
import json
from pathlib import Path

OUT = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("profile_driver", OUT / "profile.py")
profile = importlib.util.module_from_spec(spec)
spec.loader.exec_module(profile)
driver = profile.driver
driver.SAMPLES.extend(json.loads(line) for line in (OUT / "samples.jsonl").read_text().splitlines())
original_pair = profile.pair


def pair(scenario, round_, profiled):
    try:
        original_pair(scenario, round_, profiled)
    except AssertionError:
        path = OUT / "raw" / f"{scenario}-{round_}-struo.log.gz"
        rows = [json.loads(line) for line in gzip.open(path, "rt")]
        messages = [row["fields"].get("message") for row in rows]
        if messages.count("reused the settled graph") == 1:
            raise
        driver.save_json(OUT / f"{scenario}-{round_}-reuse-miss.json", dict(
            settled_reuse=messages.count("reused the settled graph"),
            expansions=messages.count("expanded deferred graph"),
            scope="Retained failed warm-state precondition, not pooled into settled-reuse attribution"))
        # The original pair stops at its precondition failure. Keep the other
        # tool's observation too, with no profiler command nesting.
        driver.NATIVE, driver.STRUO = list(native), list(struo)
        if round_ % 2 == 0:
            profile.warm.measure(scenario, round_, "cargo", 2)
        for flag in ["version", "help"]:
            assert (OUT / "raw" / f"{scenario}-{round_}-cargo.{flag}").read_bytes() == (
                OUT / "raw" / f"{scenario}-{round_}-struo.{flag}").read_bytes()


native, struo = list(driver.NATIVE), list(driver.STRUO)
assert driver.digest(driver.BINARY) == profile.warm.SHA256
source_hashes = json.loads((OUT / "warm-metadata.json").read_text())["source_hashes"]
assert all(driver.digest(driver.REPO / path) == sha for path, sha in source_hashes.items())
assert not driver.execute(["git", "diff", "--", "helix-term/src", "helix-core/src"])
driver.save_json(OUT / "resume-metadata.json", dict(
    harness_sha256=driver.digest(Path(__file__)),
    retained_initial_builds=len(driver.SAMPLES),
    initial_stop="Warm-state assertion after successful leaf-2 Struo build; source restored by finally",
    policy="Five additional alternating pairs; any cache misses retained and separately classified"))
leaf = driver.WORK / "helix-term/src/commands.rs"
original = leaf.read_bytes()
try:
    profile.warm.measure("initial-missing-native", 2, "cargo", 2)
    pair("resume-prime", 1, False)
    for round_ in range(3, 8):
        with leaf.open("ab") as file:
            file.write(f"\n// complete-inputs-graph-loading-profile-resumed-leaf-novel-{round_}\n".encode())
        (OUT / "raw" / f"leaf-{round_}.patch").write_bytes(driver.execute(["git", "diff", "HEAD", "--binary"]))
        pair("leaf", round_, True)
    leaf.write_bytes(original)
    pair("revert", 1, False)
    assert driver.digest(driver.BINARY) == profile.warm.SHA256
    assert all(driver.digest(driver.REPO / path) == sha for path, sha in source_hashes.items())
    assert not driver.execute(["git", "diff", "--", "helix-term/src", "helix-core/src"])
    driver.save_json(OUT / "validation.json", dict(
        builds=len(driver.SAMPLES), all_executed_output_pairs_match=True,
        interrupted_round_2_native_missing=True,
        initial_missing_native_control="Measured after source restoration, not paired with interrupted edit",
        source_restored=True, binary_unchanged=True, source_hashes_unchanged=True))
finally:
    leaf.write_bytes(original)
    driver.summarize()
