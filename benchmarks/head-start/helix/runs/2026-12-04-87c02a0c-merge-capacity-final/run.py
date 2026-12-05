#!/usr/bin/env python3
"""Warm native/candidate comparison bracketed by the pinned previous executable."""
import argparse
import datetime
import gzip
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil

ROOT = Path(__file__).resolve().parent
parser = argparse.ArgumentParser()
parser.add_argument("phase", choices=["before", "candidate", "after"])
PHASE = parser.parse_args().phase
OUT = ROOT / PHASE
SPEC = importlib.util.spec_from_file_location("original_driver", ROOT / "original-driver.py")
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)
driver.OUT = OUT
driver.BINARY = driver.STATE / ("struo-merge-capacity-final" if PHASE == "candidate" else "struo-post-replay")
driver.STRUO[3] = str(driver.BINARY)
PREFIX = f"merge-capacity-final-20261204-{PHASE}"


def measure(scenario, round_, tool, order):
    for path in [driver.STATE, driver.STATE / "cache/struo"]:
        assert shutil.disk_usage(path).free > 800 * 1024**2, f"Disk safety stop: {path}"
    previous = len(driver.SAMPLES)
    try:
        return driver.measure(scenario, round_, tool, order)
    finally:
        if tool == "struo" and len(driver.SAMPLES) > previous:
            sample = driver.SAMPLES[-1]
            matches = []
            for path in (driver.STATE / "logs/struo/logs").glob("*.log"):
                with path.open() as file:
                    start = next((row for row in map(json.loads, file)
                                  if row.get("fields", {}).get("message") == "session started"), None)
                if start and start["fields"].get("command") == "build":
                    stamp = datetime.datetime.fromisoformat(start["timestamp"].replace("Z", "+00:00")).timestamp()
                    if sample["started"] <= stamp <= sample["started"] + sample["seconds"]:
                        matches.append(path)
            assert len(matches) == 1, matches
            (OUT / "raw" / f"{scenario}-{round_}-struo.log.gz").write_bytes(gzip.compress(matches[0].read_bytes()))


def pair(scenario, round_):
    order = ["cargo", "struo"] if round_ % 2 else ["struo", "cargo"]
    outputs = [measure(scenario, round_, tool, index + 1) for index, tool in enumerate(order)]
    assert outputs[0] == outputs[1], (scenario, round_)
    return outputs[0]


def main():
    assert not OUT.exists(), "Retained observations must not be overwritten"
    for check in ["analysis-bin-tests", "clippy"]:
        assert (ROOT / "verification" / f"{check}.status").read_text().strip() == "0"
    pins = json.loads((ROOT / "pins.json").read_text())
    expected_binary = pins["candidate" if PHASE == "candidate" else "baseline"]
    assert driver.digest(driver.BINARY) == expected_binary
    assert driver.execute(["git", "rev-parse", "HEAD"]).decode().strip() == driver.HELIX
    assert not driver.execute(["git", "diff", "--", "helix-term/src", "helix-core/src"])
    assert not (driver.WORK / "target").exists()
    assert (driver.WORK / "struo.toml").read_text() == '[local_execution_state]\nenabled = true\nmax_size = "2GiB"\n'
    source_paths = pins["source_hashes"]
    assert all(driver.digest(driver.REPO / path) == sha for path, sha in source_paths.items())
    (OUT / "raw").mkdir(parents=True)
    shutil.copy2(driver.WORK / "struo.toml", OUT / "struo.toml")
    patch = ROOT / ("source.patch" if PHASE == "candidate" else "baseline.patch")
    shutil.copy2(patch, OUT / "source.patch")
    (OUT / "setup.patch").write_bytes(driver.execute(["git", "diff", "HEAD", "--binary", "--", ".cargo/config.toml", "Cargo.toml"]))
    driver.save_json(OUT / "meta.json", dict(
        measured_at_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(), phase=PHASE,
        base_revision=driver.execute(["git", "rev-parse", "HEAD"], driver.REPO).decode().strip(),
        build_status="Unpublished pinned release executables, base plus respective retained patches; not exact published main",
        binary_sha256=expected_binary, helix_revision=driver.HELIX,
        source_hashes=source_paths, source_patch_sha256=driver.digest(patch),
        original_driver_sha256=driver.digest(ROOT / "original-driver.py"),
        harness_sha256=driver.digest(ROOT / "run.py"), lock_sha256=driver.digest(driver.WORK / "Cargo.lock"),
        edit_prefix=PREFIX, native_argv=driver.NATIVE + ["--offline"], struo_argv=driver.STRUO,
        environment_overrides={key: driver.ENV[key] for key in [
            "CARGO_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "STRUO_CACHE_PROVIDER",
            "STRUO_CACHE_MAX_SIZE", "RUSTUP_TOOLCHAIN", "HELIX_DISABLE_AUTO_GRAMMAR_BUILD"]},
        host=driver.execute(["uname", "-a"], driver.REPO).decode(),
        cpu=driver.execute(["lscpu"], driver.REPO).decode(), memory=Path("/proc/meminfo").read_text(),
        rustc=driver.execute(["rustc", "-Vv"], driver.REPO).decode(), cargo=driver.execute(["cargo", "-Vv"], driver.REPO).decode(),
        state_origin="Continuation of independent native/Struo local states; one local CAS GC to5GiB before this comparison, then each phase re-primes after executable switch; original acquisition/creation not repeated; rejected merged-input cache experiment retained separately",
        scope="20 alternating pairs each unchanged, cumulative novel leaf/core; five semantic changes/reverts; single leaf/core reverts",
        cache="Local only, native incremental defaults, Struo state enabled2GiB; prefetched dependencies, unflushed OS cache; no concurrent build/render/profile",
        design="Sequential baseline-before/candidate/baseline-after blocks, each with interleaved native controls; not randomized candidate/baseline pairs"))
    paths = [driver.WORK / name for name in ["helix-term/src/commands.rs", "helix-core/src/lib.rs", "helix-term/src/main.rs"]]
    originals = {path: path.read_bytes() for path in paths}
    try:
        pair("prime", 1)
        for round_ in range(1, 21):
            pair("unchanged", round_)
        for scenario, path in zip(["leaf", "core"], paths):
            for round_ in range(1, 21):
                with path.open("ab") as file:
                    file.write(f"\n// {PREFIX}-{scenario}-novel-{round_}\n".encode())
                (OUT / "raw" / f"{scenario}-{round_}.patch").write_bytes(driver.execute(["git", "diff", "HEAD", "--binary"]))
                pair(scenario, round_)
            path.write_bytes(originals[path])
            pair(f"{scenario}-revert", 1)
        main_rs = paths[-1]
        original = originals[main_rs].decode()
        before = 'println!("helix {}", VERSION_AND_GIT_HASH);'
        assert original.count(before) == 1
        for round_ in range(1, 6):
            prefix = f"helix-probe-{PREFIX}-{round_}"
            main_rs.write_text(original.replace(before, f'println!("{prefix} {{}}", VERSION_AND_GIT_HASH);'))
            (OUT / "raw" / f"semantic-change-{round_}.patch").write_bytes(driver.execute(["git", "diff", "HEAD", "--binary"]))
            assert pair("semantic-change", round_)["--version"].startswith(prefix + " ")
            main_rs.write_bytes(originals[main_rs])
            assert pair("semantic-revert", round_)["--version"].startswith("helix ")
        assert driver.digest(driver.BINARY) == expected_binary
        assert all(driver.digest(driver.REPO / path) == sha for path, sha in source_paths.items())
        inventory = {}
        for name in ["resolution.json", "deferred-graph.json"]:
            path = driver.WORK / ".struo" / name
            value = json.loads(path.read_text())
            graph = value["graph"]
            if isinstance(graph, dict):
                targets = []
                for entry in graph["targets"]:
                    target = dict(entry["target"])
                    if entry["definition"] is not None:
                        target["definition_deps"] = graph["definitions"][entry["definition"]]
                    if entry["expansion"] is not None:
                        target["deferred"] = graph["expansions"][entry["expansion"]]
                    targets.append(target)
            else:
                targets = graph
            canonical = json.dumps(sorted(targets, key=lambda target: target["label"]["id"]),
                                   sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()
            inventory[name] = dict(bytes=path.stat().st_size, schema=value["schema"], targets=len(targets),
                                   canonical_graph_sha256=hashlib.sha256(canonical).hexdigest())
        driver.save_json(OUT / "graph-inventory.json", inventory)
        driver.save_json(OUT / "validation.json", dict(
            paired_version_help=True, novel_semantic_versions=5, semantic_reverts=5,
            observations=len(driver.SAMPLES), source_and_binary_hashes_unchanged=True,
            dependency_option_removed_source_controls=False, full_editor_behavior=False))
    finally:
        for path, original in originals.items():
            path.write_bytes(original)
        driver.summarize()


if __name__ == "__main__":
    main()
