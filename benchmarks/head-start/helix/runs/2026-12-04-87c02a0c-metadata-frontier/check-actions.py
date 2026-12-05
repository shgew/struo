#!/usr/bin/env python3
"""Compare complete declared action identities between paired Struo builds."""
import collections
import gzip
import hashlib
import json
from pathlib import Path

out = Path(__file__).resolve().parent
samples = json.loads((out / "artifact-checks.json").read_text())
groups = collections.defaultdict(dict)
for sample in samples:
    if sample["variant"] == "cargo":
        continue
    scenario, round_, variant = sample["scenario"], sample["round"], sample["variant"]
    actions = collections.Counter()
    path = out / "raw" / f"{scenario}-{round_}-{variant}.log.gz"
    for line in gzip.open(path, "rt"):
        fields = json.loads(line)["fields"]
        if fields.get("message") == "completed cacheable declared graph action":
            actions[(fields["target"], fields["action_index"],
                     fields["identifier"], fields["action_digest"])] += 1
    assert sum(actions.values()) == 845, (scenario, round_, variant)
    groups[scenario, round_][variant] = actions
assert len(groups) == 17
results = []
for (scenario, round_), variants in groups.items():
    assert set(variants) == {"baseline", "candidate"}
    assert variants["baseline"] == variants["candidate"], (scenario, round_)
    serialized = json.dumps(sorted(variants["candidate"].items())).encode()
    results.append(dict(scenario=scenario, round=round_, actions=845,
                        identity_set_sha256=hashlib.sha256(serialized).hexdigest()))
(out / "action-identities.json").write_text(json.dumps(results, indent=2) + "\n")
print("PASS: all 17 paired Struo builds have identical 845-action identity/digest multisets")
