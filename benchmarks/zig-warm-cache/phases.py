#!/usr/bin/env python3
import argparse
from datetime import datetime
import json
from pathlib import Path
from statistics import median
import tarfile


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("results", type=Path)
    parser.add_argument("--mode", choices=("baseline", "candidate"), default="candidate")
    args = parser.parse_args()
    runs = [json.loads(line) for line in (args.results / "samples.jsonl").read_text().splitlines()]
    native = {(row["phase"], row["round"]): row["wall_ns"] / 1e6 for row in runs if row["mode"] == "native"}
    rows = [row for row in runs if row["mode"] == args.mode and row["phase"] != "seed"]
    sessions = []
    with tarfile.open(args.results / f"{args.mode}-sessions.tar.gz") as archive:
        for entry in sorted(archive.getmembers(), key=lambda member: member.name):
            if not entry.isfile():
                continue
            events = {}
            for line in archive.extractfile(entry):
                event = json.loads(line)
                fields = event["fields"]
                name = fields.get("message")
                if name in ("spawning local command", "local command finished"):
                    if Path(fields["program"]).name != "zig":
                        continue
                events.setdefault(name, []).append(datetime.fromisoformat(event["timestamp"]))
            if "reused the derived graph" in events:
                sessions.append((entry.name, events))

    samples = []
    for row, (session, events) in zip(rows, sessions, strict=True):
        def first(name):
            return events[name][0]

        def ms(start, end):
            return (end - start).total_seconds() * 1000

        start = first("session started")
        finish = first("session finished")
        schema = first("reused cached prelude schemas")
        receipt = first("build receipt requires validation")
        graph = first("reused the derived graph")
        analysis = first("building graph target through Starlark analysis")
        wall = row["wall_ns"] / 1e6
        native_wall = native[row["phase"], row["round"]]
        sample = dict(phase=row["phase"], round=row["round"], session=session,
                      wall_ms=wall, native_wall_ms=native_wall, paired_gap_ms=wall - native_wall,
                      outside_session_ms=wall - ms(start, finish),
                      startup_through_receipt_ms=ms(start, receipt),
                      receipt_to_schema_hit_ms=ms(receipt, schema),
                      schema_hit_to_graph_reuse_ms=ms(schema, graph),
                      graph_reuse_to_analysis_ms=ms(graph, analysis))
        launches = events.get("spawning local command", [])
        exits = events.get("local command finished", [])
        if row["phase"] == "no-op":
            assert not launches and not exits, session
            sample["analysis_to_finish_ms"] = ms(analysis, finish)
        else:
            assert len(launches) == len(exits) == 3 and max(launches) < min(exits), session
            spawn, exit_ = min(launches), max(exits)
            window = ms(spawn, exit_)
            sample.update(analysis_to_first_spawn_ms=ms(analysis, spawn),
                          last_exit_to_finish_ms=ms(exit_, finish),
                          compiler_window_ms=window, outside_compiler_window_ms=wall - window,
                          compiler_window_minus_native_wall_ms=window - native_wall)
        samples.append(sample)
    summary = {}
    for phase in ("no-op", "edit"):
        selected = [row for row in samples if row["phase"] == phase]
        summary[phase] = {key: median(row[key] for row in selected) for key in selected[0] if key.endswith("_ms")}
    print(json.dumps(dict(medians=summary, samples=samples), indent=2))


if __name__ == "__main__":
    main()
