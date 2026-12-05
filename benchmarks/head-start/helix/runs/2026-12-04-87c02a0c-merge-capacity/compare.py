#!/usr/bin/env python3
"""Compare independent warm blocks and reconstruct elapsed command boundaries."""
import datetime
import gzip
import json
from pathlib import Path
import statistics

ROOT = Path(__file__).resolve().parent


def boundaries(path):
    rows = [json.loads(line) for line in gzip.open(path, "rt")]
    stamp = lambda row: datetime.datetime.fromisoformat(row["timestamp"].replace("Z", "+00:00")).timestamp()
    start, end, commands, pending = None, None, [], {}
    derived, settled = None, None
    for row in rows:
        message = row["fields"].get("message")
        if message == "session started":
            assert start is None
            start = stamp(row)
        elif message == "session finished":
            assert end is None
            end = stamp(row)
        elif message == "reused the derived graph":
            assert derived is None
            derived = stamp(row)
        elif message == "reused the settled graph":
            assert settled is None
            settled = stamp(row)
        elif message == "spawning local command":
            key = row["span"]["identifier"]
            assert key not in pending
            pending[key] = stamp(row)
        elif message == "local command finished":
            commands.append((pending.pop(row["span"]["identifier"]), stamp(row)))
    assert start is not None and end is not None and not pending and len(commands) == 4
    union = []
    for left, right in sorted(commands):
        if union and left <= union[-1][1]:
            union[-1][1] = max(right, union[-1][1])
        else:
            union.append([left, right])
    active = sum(right-left for left, right in union)
    return dict(session=end-start, before_first=union[0][0]-start, command_union=active,
                outside_commands=end-start-active, through_derived=derived-start if derived is not None else None,
                through_settled=settled-start if settled is not None else None, derived_to_settled=settled-derived if settled is not None and derived is not None else None,
                settled_to_first=union[0][0]-settled if settled is not None else None,
                gaps_tail=end-union[0][0]-active)


def main():
    summaries, logs = {}, {}
    for phase in ["before", "candidate", "after"]:
        directory = ROOT / phase
        summaries[phase] = json.loads((directory / "summary.json").read_text())
        observations = [boundaries(directory / "raw" / f"leaf-{i}-struo.log.gz") for i in range(1, 21)]
        measured = {key: [row[key] for row in observations if row[key] is not None] for key in observations[0]}
        logs[phase] = dict(observations=observations,
            counts={key: len(values) for key, values in measured.items()},
            medians={key: statistics.median(values) if values else None for key, values in measured.items()})
    comparisons = {}
    for scenario in summaries["candidate"]:
        candidate = summaries["candidate"][scenario]
        comparisons[scenario] = dict(candidate=candidate, brackets={})
        for phase in ["before", "after"]:
            baseline = summaries[phase][scenario]
            comparisons[scenario]["brackets"][phase] = dict(
                baseline=baseline,
                candidate_over_baseline=candidate["struo"]["median"] / baseline["struo"]["median"],
                native_candidate_over_baseline=candidate["cargo"]["median"] / baseline["cargo"]["median"],
                relative_native_ratio=candidate["ratio_of_medians"] / baseline["ratio_of_medians"])
    result = dict(comparisons=comparisons, leaf_boundaries=logs,
                  limitations="Sequential brackets, not randomized candidate/baseline pairs; native controls do not remove all drift. Component medians are not additive.")
    (ROOT / "comparison.json").write_text(json.dumps(result, indent=2)+"\n")
    for scenario in ["unchanged", "leaf", "core"]:
        print(scenario, {phase: {tool: round(summaries[phase][scenario][tool]["median"], 6)
                                 for tool in ["cargo", "struo"]} for phase in summaries})
    print("leaf elapsed boundary medians", {phase: values["medians"] for phase, values in logs.items()})


if __name__ == "__main__":
    main()
