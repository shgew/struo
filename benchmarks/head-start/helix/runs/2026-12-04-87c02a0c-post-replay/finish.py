"""Complete only seven controls interrupted after all baseline-after timings."""
import hashlib
import importlib.util
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("compact_run", ROOT / "run.py")
run = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run)
assert run.PHASE == "after"
driver, out = run.driver, run.OUT
pins = json.loads((ROOT / "pins.json").read_text())
assert driver.digest(driver.BINARY) == pins["baseline"]
assert all(driver.digest(driver.REPO / path) == sha for path, sha in pins["source_hashes"].items())
driver.SAMPLES.extend(json.loads(row) for row in (out / "samples.jsonl").read_text().splitlines())
assert len(driver.SAMPLES) == 139
assert driver.SAMPLES[-1]["scenario"] == "semantic-change" and driver.SAMPLES[-1]["round"] == 4
assert driver.SAMPLES[-1]["tool"] == "struo"
assert not driver.execute(["git", "diff", "--", "helix-term/src", "helix-core/src"])
main_rs = driver.WORK / "helix-term/src/main.rs"
original = main_rs.read_bytes()
before = 'println!("helix {}", VERSION_AND_GIT_HASH);'
assert original.decode().count(before) == 1
try:
    prefix = f"helix-probe-{run.PREFIX}-4"
    main_rs.write_text(original.decode().replace(before, f'println!("{prefix} {{}}", VERSION_AND_GIT_HASH);'))
    outputs = run.measure("semantic-change", 4, "cargo", 2)
    for flag in ["version", "help"]:
        assert outputs[f"--{flag}"].encode() == (out / "raw" / f"semantic-change-4-struo.{flag}").read_bytes()
    assert outputs["--version"].startswith(prefix + " ")
    main_rs.write_bytes(original)
    assert run.pair("semantic-revert", 4)["--version"].startswith("helix ")
    for round_ in [5]:
        prefix = f"helix-probe-{run.PREFIX}-{round_}"
        main_rs.write_text(original.decode().replace(before, f'println!("{prefix} {{}}", VERSION_AND_GIT_HASH);'))
        (out / "raw" / f"semantic-change-{round_}.patch").write_bytes(driver.execute(["git", "diff", "HEAD", "--binary"]))
        assert run.pair("semantic-change", round_)["--version"].startswith(prefix + " ")
        main_rs.write_bytes(original)
        assert run.pair("semantic-revert", round_)["--version"].startswith("helix ")
    inventory = {}
    for name in ["resolution.json", "deferred-graph.json"]:
        path = driver.WORK / ".struo" / name
        value = json.loads(path.read_text())
        graph = value["graph"]
        targets = []
        for entry in graph["targets"]:
            target = dict(entry["target"])
            if entry["definition"] is not None:
                target["definition_deps"] = graph["definitions"][entry["definition"]]
            if entry["expansion"] is not None:
                target["deferred"] = graph["expansions"][entry["expansion"]]
            targets.append(target)
        canonical = json.dumps(sorted(targets, key=lambda target: target["label"]["id"]),
                               sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()
        inventory[name] = dict(bytes=path.stat().st_size, schema=value["schema"], targets=len(targets),
                               canonical_graph_sha256=hashlib.sha256(canonical).hexdigest())
    driver.save_json(out / "graph-inventory.json", inventory)
    assert len(driver.SAMPLES) == 146
    assert driver.digest(driver.BINARY) == pins["baseline"]
    assert all(driver.digest(driver.REPO / path) == sha for path, sha in pins["source_hashes"].items())
    driver.save_json(out / "validation.json", dict(
        paired_version_help=True, novel_semantic_versions=5, semantic_reverts=5,
        observations=len(driver.SAMPLES), source_and_binary_hashes_unchanged=True,
        dependency_option_removed_source_controls=False, full_editor_behavior=False,
        continuation="Seven extra control builds after disk guard; no main timing repeated",
        continuation_sha256=driver.digest(ROOT / "finish.py")))
finally:
    main_rs.write_bytes(original)
    driver.summarize()
