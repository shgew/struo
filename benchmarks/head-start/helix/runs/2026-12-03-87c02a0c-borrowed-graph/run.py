#!/usr/bin/env python3
"""Interleave native and two unpublished builds against one fixed seed."""
import importlib.util
import json
from pathlib import Path
import statistics
import subprocess

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[4]
SPEC = importlib.util.spec_from_file_location("original_driver", OUT / "original-driver.py")
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)
driver.OUT = OUT
BINARIES = {
    "baseline": Path("/home/user/helix-benchmark-state/struo-directory-reuse"),
    "candidate": Path("/home/user/helix-benchmark-state/struo-borrowed-graph"),
}
EXPECTED = {
    "baseline": "7382fad09226547cb169528e0db01fdfde8f65a5e0bac317c984fba0889b0fe3",
    "candidate": (OUT / "candidate.sha256").read_text().split()[0],
}


def measure(scenario, round_, variant):
    driver.fresh(scenario, round_)
    tool = "cargo" if variant == "cargo" else "struo"
    if tool == "struo":
        driver.STRUO = list(driver.STRUO)
        driver.STRUO[3] = str(BINARIES[variant])
    previous_count = len(driver.SAMPLES)
    try:
        return driver.measure(scenario, round_, tool)
    finally:
        if len(driver.SAMPLES) > previous_count:
            row = driver.SAMPLES[-1]
            row["variant"] = variant
            if tool == "struo":
                for file in (OUT / "raw").glob(f"{scenario}-{round_}-struo.*"):
                    file.rename(file.with_name(file.name.replace("-struo.", f"-{variant}.")))
            (OUT / "samples.jsonl").write_text("".join(json.dumps(row) + "\n" for row in driver.SAMPLES))
            driver.save("artifact-checks.json", driver.SAMPLES)


def summarize():
    summary = {}
    for variant in ["cargo", "baseline", "candidate"]:
        for scenario in ["fresh", "leaf", "core", "semantic", "revert"]:
            values = [r["seconds"] for r in driver.SAMPLES
                      if r["variant"] == variant and r["scenario"] == scenario and r["status"] == 0]
            if values:
                summary.setdefault(variant, {})[scenario] = dict(
                    n=len(values), median=statistics.median(values), minimum=min(values), maximum=max(values))
    driver.save("summary.json", summary)


def main():
    assert not (OUT / "samples.jsonl").exists()
    assert (driver.STATE / "seed").exists()
    (OUT / "raw").mkdir()
    for variant, binary in BINARIES.items():
        assert driver.digest(binary) == EXPECTED[variant]
    source_paths = ["crates/struo-frontend/prelude/cargo_solver.star",
                    "crates/struo-frontend/prelude/cargo_graph.star",
                    "crates/struo-cli/src/commands/graph/analysis/source_digest_cache.rs",
                    "crates/struo-cli/src/commands/graph/analysis/scheduler/deferred.rs",
                    "crates/struo-frontend/src/analysis/engine/deferred_graph.rs",
                    "crates/struo-frontend/src/workspace_validator.rs"]
    patch = subprocess.check_output(["git", "diff", "HEAD", "--", *source_paths], cwd=ROOT)
    (OUT / "source.patch").write_bytes(patch)
    driver.save("meta.json", dict(
        measured_at_utc=driver.datetime.datetime.now(driver.datetime.timezone.utc).isoformat(),
        host=driver.execute(["uname", "-a"], driver.STATE).decode(),
        cpu=driver.execute(["lscpu"], driver.STATE).decode(),
        memory=Path("/proc/meminfo").read_text(),
        rustc=driver.execute(["rustc", "-Vv"], driver.STATE).decode(),
        cargo=driver.execute(["cargo", "-Vv"], driver.STATE).decode(),
        base_revision=subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT).decode().strip(),
        fetched_main=subprocess.check_output(["git", "rev-parse", "origin/main"], cwd=ROOT).decode().strip(),
        published_source_delta=subprocess.check_output(["git", "diff", "--stat", "HEAD", "origin/main", "--", "Cargo.toml", "Cargo.lock", "crates"], cwd=ROOT).decode(),
        binary_sha256=EXPECTED, candidate_status="Unpublished local release build, base plus source.patch",
        baseline_status="Previous unpublished directory-reuse release build, base plus baseline.patch",
        baseline_patch_sha256=driver.digest(OUT / "baseline.patch"),
        source_patch_sha256=driver.digest(OUT / "source.patch"),
        harness_sha256={name: driver.digest(OUT / name) for name in ("run.py", "check.py")},
        source_hashes={path: driver.digest(ROOT / path) for path in source_paths},
        original_driver_sha256=driver.digest(OUT / "original-driver.py"),
        state_path=str(driver.STATE),
        seed="Unmodified original default-mode seed from9cbebd57-cache-restore; creation58.908448247s excluded",
        method="Five triplets per scenario, reversed tool order on alternating rounds; fresh checkout and original seed reset per observation; common native control, no competing builds or rendering",
        compiler_state="Native incremental default, Struo default shared-cache stateless mode; no local outputs/state",
        native_argv=driver.NATIVE,
        original_metadata=json.loads((OUT.parent / "2026-12-03-9cbebd57-cache-restore/meta.json").read_text())))
    try:
        for round_ in range(1, 6):
            for scenario in ["fresh", "leaf", "core"]:
                order = ["cargo", "baseline", "candidate"]
                if round_ % 2 == 0:
                    order.reverse()
                outputs = [measure(scenario, round_, variant) for variant in order]
                assert outputs[0] == outputs[1] == outputs[2]
        for scenario in ["semantic", "revert"]:
            outputs = [measure(scenario, 1, variant) for variant in ["cargo", "baseline", "candidate"]]
            assert outputs[0] == outputs[1] == outputs[2]
            assert outputs[0][0].startswith(b"helix-cache-probe " if scenario == "semantic" else b"helix ")
        for variant, binary in BINARIES.items():
            assert driver.digest(binary) == EXPECTED[variant]
        assert all(driver.digest(ROOT / path) == json.loads((OUT / "meta.json").read_text())["source_hashes"][path]
                   for path in source_paths)
        manifest = json.loads((OUT.parent / "2026-12-03-9cbebd57-cache-restore/seed-manifest.json").read_text())
        assert manifest == {str(f.relative_to(driver.STATE / "seed")):
                            dict(bytes=f.stat().st_size, sha256=driver.digest(f))
                            for f in sorted((driver.STATE / "seed").rglob("*")) if f.is_file()}
        driver.save("validation.json", dict(paired_outputs_match=True, semantic_change_and_revert=True,
                                            seed_unchanged=True, observations=len(driver.SAMPLES)))
    finally:
        summarize()


if __name__ == "__main__":
    main()
