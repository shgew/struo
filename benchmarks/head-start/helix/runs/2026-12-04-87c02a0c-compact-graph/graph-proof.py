"""Capture an extra untimed graph probe, or verify its retained cache files offline."""
import gzip
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parent
PROOF = ROOT / "graph-proof"


def capture():
    assert not PROOF.exists()
    PROOF.mkdir()
    spec = importlib.util.spec_from_file_location("original_driver", ROOT / "original-driver.py")
    driver = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(driver)
    pins = json.loads((ROOT / "pins.json").read_text())
    binary = driver.STATE / "struo-compact-graph"
    assert driver.digest(binary) == pins["candidate"]
    assert not driver.execute(["git", "diff", "--", "helix-term/src", "helix-core/src"])
    for name in ["resolution.json", "deferred-graph.json"]:
        (PROOF / f"baseline-{name}.gz").write_bytes(gzip.compress((driver.WORK / ".struo" / name).read_bytes()))
    argv = list(driver.STRUO)
    argv[3] = str(binary)
    start = time.perf_counter()
    output = subprocess.run(argv, cwd=driver.WORK, env=driver.ENV, capture_output=True)
    elapsed = time.perf_counter() - start
    (PROOF / "probe.stdout").write_bytes(output.stdout)
    (PROOF / "probe.stderr").write_bytes(output.stderr)
    (PROOF / "probe.json").write_text(json.dumps(dict(
        argv=argv, status=output.returncode, seconds=elapsed, binary_sha256=pins["candidate"],
        scope="Extra untimed proof capture after all benchmark populations; excluded from their statistics"), indent=2) + "\n")
    assert output.returncode == 0
    for name in ["resolution.json", "deferred-graph.json"]:
        (PROOF / f"candidate-{name}.gz").write_bytes(gzip.compress((driver.WORK / ".struo" / name).read_bytes()))
    for flag in ["version", "help"]:
        actual = driver.execute([str(driver.artifact("struo")), "--" + flag])
        (PROOF / f"probe.{flag}").write_bytes(actual)
        assert actual == (ROOT / "after/raw" / f"semantic-revert-5-cargo.{flag}").read_bytes()
    assert all(driver.digest(driver.REPO / path) == sha for path, sha in pins["source_hashes"].items())


def verify():
    for name in ["resolution.json", "deferred-graph.json"]:
        hashes = []
        for phase, reference in [("baseline", "after"), ("candidate", "candidate")]:
            value = json.loads(gzip.decompress((PROOF / f"{phase}-{name}.gz").read_bytes()))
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
            checksum = hashlib.sha256(canonical).hexdigest()
            inventory = json.loads((ROOT / reference / "graph-inventory.json").read_text())[name]
            assert checksum == inventory["canonical_graph_sha256"]
            assert len(targets) == inventory["targets"] and value["schema"] == inventory["schema"]
            hashes.append(checksum)
        assert hashes[0] == hashes[1]
    print("PASS exact reconstructed seed and settled graphs, against both retained benchmark inventories")


if "--capture" in sys.argv:
    capture()
verify()
