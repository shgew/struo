"""Recompute callback phase clocks and rounded TimeFlame attribution."""
import collections
import gzip
import json
from pathlib import Path

OUT = Path(__file__).resolve().parent


def main():
    results = {}
    identities = {}
    for variant in ("before", "after"):
        directory = OUT / f"leaf-{variant}"
        phases = collections.defaultdict(collections.Counter)
        self_ms = collections.Counter()
        inclusive_ms = collections.Counter()
        rounds = []
        for file in sorted(directory.glob("*.json")):
            row = json.loads(file.read_text())
            rounds.append(dict(index=file.stem, **row))
            group = phases[row["implementation"]]
            group["calls"] += 1
            for key, value in row.items():
                if key.endswith("_seconds"):
                    group[key] += value
            for line in file.with_suffix(".stacks").read_text().splitlines():
                stack, value = line.rsplit(" ", 1)
                names = stack.split(";")
                self_ms[names[-1]] += int(value)
                for name in set(names):
                    inclusive_ms[name] += int(value)
        checks = json.loads((OUT / f"leaf-{variant}-checks.json").read_text())
        assert len(checks) == 1 and checks[0]["status"] == 0
        counts = collections.Counter()
        actions = collections.Counter()
        for line in gzip.open(OUT / f"raw/leaf-1-{variant}.log.gz", "rt"):
            fields = json.loads(line)["fields"]
            if fields.get("message") == "expanded deferred graph":
                counts["expansions"] += 1
            elif fields.get("message") == "completed cacheable declared graph action":
                counts[fields["cache"]] += 1
                actions[(fields["target"], fields["action_index"], fields["identifier"], fields["action_digest"]) ] += 1
        assert len(rounds) == counts["expansions"] == (110 if variant == "before" else 21)
        assert counts["hit"] == 841 and counts["miss"] == 4
        identities[variant] = actions
        results[variant] = dict(
            phases=phases, rounds=rounds, action_counts=counts,
            top_self_ms=self_ms.most_common(30), top_inclusive_ms=inclusive_ms.most_common(30),
            profile_wall_seconds=checks[0]["seconds"],
            warning="Instrumented single diagnostic, not benchmark statistics; TimeFlame rounds each stack to milliseconds, inclusive values overlap")
    assert identities["before"] == identities["after"]
    for flag in ("help", "version"):
        assert (OUT / f"raw/leaf-1-before.{flag}").read_bytes() == (OUT / f"raw/leaf-1-after.{flag}").read_bytes()
    (OUT / "analysis.json").write_text(json.dumps(results, indent=2) + "\n")
    print("PASS: 110→21 expansion profiles, identical 845 action identities/digests and executable outputs")
    for variant, result in results.items():
        print(variant, json.dumps(result["phases"]))


if __name__ == "__main__":
    main()
