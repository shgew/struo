"""Recompute session phase boundaries from the uninstrumented run logs."""
import collections
import datetime
import gzip
import json
from pathlib import Path
import statistics

OUT = Path(__file__).resolve().parent


def timestamp(row):
    return datetime.datetime.fromisoformat(row["timestamp"].replace("Z", "+00:00")).timestamp()


def main():
    samples = json.loads((OUT / "artifact-checks.json").read_text())
    results = []
    grouped = collections.defaultdict(list)
    for sample in samples:
        if sample["variant"] == "cargo":
            continue
        scenario, variant, round_ = sample["scenario"], sample["variant"], sample["round"]
        rows = [json.loads(line) for line in gzip.open(OUT / "raw" / f"{scenario}-{round_}-{variant}.log.gz", "rt")]
        started = [row for row in rows if row["fields"].get("message") == "session started"]
        finished = [row for row in rows if row["fields"].get("message") == "session finished"]
        assert len(started) == len(finished) == 1
        start, end = timestamp(started[0]), timestamp(finished[0])
        pending = {}
        intervals = []
        for row in rows:
            message = row["fields"].get("message")
            if message in ("spawning local command", "local command finished"):
                identifier = row["span"]["identifier"]
                if message == "spawning local command":
                    assert identifier not in pending
                    pending[identifier] = timestamp(row) - start
                else:
                    intervals.append([pending.pop(identifier), timestamp(row) - start])
        assert not pending
        assert len(intervals) == {"fresh": 0, "leaf": 4, "core": 8, "semantic": 3, "revert": 0}[scenario]
        union = []
        for begin, finish in sorted(intervals):
            if union and begin <= union[-1][1]:
                union[-1][1] = max(union[-1][1], finish)
            else:
                union.append([begin, finish])
        result = dict(scenario=scenario, variant=variant, round=round_, session_seconds=end-start,
                      before_first_command_seconds=union[0][0] if union else None,
                      declared_command_union_seconds=sum(b-a for a, b in union))
        results.append(result)
        if scenario in ("leaf", "core"):
            grouped[scenario, variant].append(result["before_first_command_seconds"])
    medians = {f"{scenario}-{variant}": dict(n=len(values), median=statistics.median(values),
                                           minimum=min(values), maximum=max(values))
               for (scenario, variant), values in grouped.items()}
    (OUT / "phases.json").write_text(json.dumps(dict(observations=results, pre_command=medians), indent=2) + "\n")
    print("PASS: all 34 Struo session boundaries and declared command intervals")
    print(json.dumps(medians, indent=2))


if __name__ == "__main__":
    main()
