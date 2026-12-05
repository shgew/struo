#!/usr/bin/env python3
"""Complete only the seven controls missing after the disk-safety stop."""
import datetime
import importlib.util
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent
sys.argv = [str(ROOT / "run.py"), "after"]
spec = importlib.util.spec_from_file_location("retained_run", ROOT / "run.py")
run = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run)
driver = run.driver
driver.SAMPLES = [json.loads(line) for line in (run.OUT / "samples.jsonl").read_text().splitlines()]
assert len(driver.SAMPLES) == 139
assert all(row["status"] == 0 for row in driver.SAMPLES)
last = driver.SAMPLES[-1]
assert (last["scenario"], last["round"], last["tool"], last["order"]) == ("semantic-change", 4, "struo", 1)
assert "Disk safety stop:" in (ROOT / "after.log").read_text()
assert not driver.execute(["git", "diff", "--", "helix-term/src", "helix-core/src"])
meta = json.loads((run.OUT / "meta.json").read_text())
pins = json.loads((ROOT / "pins.json").read_text())
assert driver.digest(ROOT / "run.py") == meta["harness_sha256"]
assert driver.digest(driver.BINARY) == pins["baseline"]
assert all(driver.digest(driver.REPO / path) == sha for path, sha in pins["source_hashes"].items())
assert driver.execute([str(driver.artifact("struo")), "--version"]) == (run.OUT / "raw/semantic-change-4-struo.version").read_bytes()
resumption = dict(
    resumed_at_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
    initial_observations=139, resumed_observations=7,
    harness_sha256=driver.digest(ROOT / "resume-controls.py"),
    note="All main timing populations finished before the stop. Semantic-change pair4 spans the interruption. Resumed controls validate correctness, not a new performance population. Compiler states and active cache contents were retained; inactive diagnostic files were relocated with symlinks to provide disk headroom.")
driver.save_json(run.OUT / "resumption.json", resumption)
main_rs = driver.WORK / "helix-term/src/main.rs"
original = main_rs.read_bytes()
before = 'println!("helix {}", VERSION_AND_GIT_HASH);'
assert original.decode().count(before) == 1
try:
    for round_ in [4, 5]:
        prefix = f"helix-probe-{run.PREFIX}-{round_}"
        main_rs.write_text(original.decode().replace(before, f'println!("{prefix} {{}}", VERSION_AND_GIT_HASH);'))
        patch = driver.execute(["git", "diff", "HEAD", "--binary"])
        patch_path = run.OUT / "raw" / f"semantic-change-{round_}.patch"
        if round_ == 4:
            assert patch == patch_path.read_bytes()
            cargo = run.measure("semantic-change", round_, "cargo", 2)
            for flag in ("version", "help"):
                assert cargo[f"--{flag}"].encode() == (run.OUT / "raw" / f"semantic-change-4-struo.{flag}").read_bytes()
            assert cargo["--version"].startswith(prefix + " ")
        else:
            assert not patch_path.exists()
            patch_path.write_bytes(patch)
            assert run.pair("semantic-change", round_)["--version"].startswith(prefix + " ")
        main_rs.write_bytes(original)
        assert run.pair("semantic-revert", round_)["--version"].startswith("helix ")
    assert len(driver.SAMPLES) == 146
    assert driver.digest(driver.BINARY) == pins["baseline"]
    assert all(driver.digest(driver.REPO / path) == sha for path, sha in pins["source_hashes"].items())
    driver.save_json(run.OUT / "validation.json", dict(
        paired_version_help=True, novel_semantic_versions=5, semantic_reverts=5,
        observations=146, source_and_binary_hashes_unchanged=True,
        dependency_option_removed_source_controls=False, full_editor_behavior=False,
        resumed_semantic_controls=True))
finally:
    main_rs.write_bytes(original)
    driver.summarize()
