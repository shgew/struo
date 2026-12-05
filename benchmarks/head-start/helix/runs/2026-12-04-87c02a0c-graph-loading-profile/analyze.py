#!/usr/bin/env python3
"""Recompute warm-leaf wall boundaries and overlapping CPU sample attribution."""
import collections
import datetime
import gzip
import hashlib
import json
from pathlib import Path
import re
import statistics

OUT = Path(__file__).resolve().parent


def phases(path):
    rows = [json.loads(line) for line in gzip.open(path, "rt")]
    by_message = collections.defaultdict(list)
    for row in rows:
        by_message[row["fields"].get("message")].append(row)
    timestamp = lambda row: datetime.datetime.fromisoformat(row["timestamp"].replace("Z", "+00:00")).timestamp()
    assert len(by_message["session started"]) == len(by_message["session finished"]) == 1
    assert len(by_message["reused the settled graph"]) == 1
    assert not by_message["expanded deferred graph"]
    assert all(row["fields"].get("changed_environment", "[]") == "[]" for row in rows)
    start = timestamp(by_message["session started"][0])
    end = timestamp(by_message["session finished"][0])
    pending, commands = {}, []
    for row in rows:
        message = row["fields"].get("message")
        if message in ("spawning local command", "local command finished"):
            key = row["span"]["identifier"]
            if message == "spawning local command":
                assert key not in pending
                pending[key] = timestamp(row) - start
            else:
                commands.append(dict(identifier=key, start=pending.pop(key), end=timestamp(row)-start))
    assert not pending and len(commands) == 4
    union = []
    for command in sorted(commands, key=lambda row: row["start"]):
        if union and command["start"] <= union[-1][1]:
            union[-1][1] = max(union[-1][1], command["end"])
        else:
            union.append([command["start"], command["end"]])
    active = sum(end_ - start_ for start_, end_ in union)
    first = union[0][0]
    derived = timestamp(by_message["reused the derived graph"][0])-start
    settled = timestamp(by_message["reused the settled graph"][0])-start
    return dict(session_started=start, session_seconds=end-start, until_derived_seconds=derived,
                derived_to_settled_seconds=settled-derived, until_settled_seconds=settled,
                before_first_command_seconds=first, command_union_seconds=active,
                remaining_gaps_tail_seconds=end-start-first-active,
                outside_commands_seconds=end-start-active, commands=commands)


def stacks(path):
    samples, current = [], None
    for line in gzip.open(path, "rt"):
        header = re.match(r"^(.*?)\s+(\d+)/(\d+)\s+([\d.]+): cpu-clock:u:", line)
        if header:
            if current:
                samples.append(current)
            current = dict(comm=header[1].strip(), pid=int(header[2]), time=float(header[4]), frames=[])
        elif line.startswith("\t"):
            assert current is not None
            frame = re.sub(r"^\s*[0-9a-f]+\s+", "", line.strip()).rsplit(" (", 1)[0]
            current["frames"].append(re.sub(r"\[[0-9a-f]+\]", "", frame))
    if current:
        samples.append(current)
    pids = collections.Counter(row["pid"] for row in samples if row["comm"] == "struo-complete-")
    root = pids.most_common(1)[0][0]
    own = [row for row in samples if row["pid"] == root]
    buckets = {
        "settled_graph_read_validate": "::deferred_replay::reader::settled",
        "settled_seed_key": "::deferred_replay::key",
        "resolution_cache": "::resolution_cache::",
        "graph_validation": "::workspace_validator::",
        "graph_cycles": "::workspace_validator::visit_target",
        "graph_visibility": "::workspace_validator::validate_visibility_edges",
        "target_validation": "::target_validator::",
        "loading_freshness": "::loading::LoadingInputs>::validate_current",
        "host_observations": "::observations::",
        "prelude_schemas": "::graph::prelude_schemas::",
        "json_io_decode": "serde_json::read::IoRead",
        "json_slice_decode": "serde_json::read::SliceRead",
        "scheduler_initialization": "::scheduler::state::BuildState>::new",
        "dependency_inputs": "::scheduler::state::BuildState>::dependency_inputs",
        "json": "serde_json::",
        "output_checks": "::SourceDigestCache>::check_output",
        "cas_stream_encoding": "::store::stream::encode",
    }
    attribution = {name: dict(samples=sum(needle in "\n".join(row["frames"]) for row in own))
                   for name, needle in buckets.items()}
    for values in attribution.values():
        values["percent_struo_user_cpu"] = 100 * values["samples"] / len(own)
    top = collections.Counter(frame for row in own for frame in set(row["frames"])
                              if frame.startswith(("struo::", "struo_frontend::", "<struo::", "<struo_frontend::")))
    graph_frames = collections.Counter(frame for row in own for frame in set(row["frames"])
                                      if "::workspace_validator::" in "\n".join(row["frames"]))
    return dict(all_samples=len(samples), struo_samples=len(own), root_pid=root,
                comms=dict(collections.Counter(row["comm"] for row in samples)),
                overlapping_cpu_attribution=attribution, top_application_frames=top.most_common(30),
                within_graph_validation_frames=graph_frames.most_common(40))


def main():
    samples = [json.loads(line) for line in (OUT / "samples.jsonl").read_text().splitlines()]
    assert len(samples) == 20 and all(row["status"] == 0 for row in samples)
    pairs = [("prime", 1), ("resume-prime", 1), ("revert", 1)] + [("leaf", i) for i in [1, 3, 4, 5, 6, 7]]
    for scenario, round_ in pairs:
        for flag in ("version", "help"):
            assert (OUT / "raw" / f"{scenario}-{round_}-cargo.{flag}").read_bytes() == (
                OUT / "raw" / f"{scenario}-{round_}-struo.{flag}").read_bytes()
    meta = json.loads((OUT / "meta.json").read_text())
    for name, expected in meta["driver_sha256"].items():
        assert hashlib.sha256((OUT / name).read_bytes()).hexdigest() == expected
    assert hashlib.sha256((OUT / "source.patch").read_bytes()).hexdigest() == meta["source_patch_sha256"]
    assert json.loads((OUT / "environment-check.json").read_text())["full_child_environment_equal"]
    unprofiled = [phases(OUT / "unprofiled" / f"leaf-{i}-struo.log.gz") for i in range(1, 21)]
    profiled = []
    for i in [1, 3, 4, 5, 6, 7]:
        result = phases(OUT / "raw" / f"leaf-{i}-struo.log.gz")
        result["round"] = i
        result["cpu"] = stacks(OUT / f"leaf-{i}-struo-stacks.txt.gz")
        html = (OUT / f"leaf-{i}-cargo-timing.html").read_text()
        units, _ = json.JSONDecoder().raw_decode(html.split("const UNIT_DATA = ", 1)[1])
        result["native_units"] = units
        assert len(units) == 3 and all(unit["name"] == "helix-term" for unit in units)
        assert "Total Lost Samples: 0" in (OUT / f"leaf-{i}-struo-self.txt").read_text()
        profiled.append(result)
    metrics = [key for key in unprofiled[0] if key not in ["commands", "session_started"]]
    summary = {key: dict(n=20, median=statistics.median(row[key] for row in unprofiled),
                         minimum=min(row[key] for row in unprofiled), maximum=max(row[key] for row in unprofiled))
               for key in metrics}
    validation = json.loads((OUT / "validation.json").read_text())
    assert validation["builds"] == 20 and validation["source_restored"] and validation["binary_unchanged"]
    missed_rows = [json.loads(line) for line in gzip.open(OUT / "raw/leaf-2-struo.log.gz", "rt")]
    messages = collections.Counter(row["fields"].get("message") for row in missed_rows)
    assert messages["expanded deferred graph"] == 21 and not messages["reused the settled graph"]
    reuse_miss = dict(round=2, expansions=21, cpu=stacks(OUT / "leaf-2-struo-stacks.txt.gz"),
                      classification="Excluded from settled-reuse population; successful build, interrupted pair retained")
    pooled = collections.Counter()
    total = sum(row["cpu"]["struo_samples"] for row in profiled)
    for row in profiled:
        pooled.update({name: value["samples"] for name, value in row["cpu"]["overlapping_cpu_attribution"].items()})
    pooled_cpu = {name: dict(samples=count, percent_struo_user_cpu=count / total * 100) for name, count in pooled.items()}
    groups = collections.defaultdict(list)
    for row in samples:
        groups[f"{row['scenario']}/{row['tool']}"].append(row["seconds"])
    diagnostic_summary = dict(
        scope="Instrumented diagnostics and controls only, not new benchmark statistics; no cross-tool ratios or interrupted-pair matching",
        cells={name: dict(n=len(values), median=statistics.median(values), minimum=min(values), maximum=max(values))
               for name, values in groups.items()})
    (OUT / "summary.json").write_text(json.dumps(diagnostic_summary, indent=2) + "\n")
    (OUT / "analysis.json").write_text(json.dumps(dict(unprofiled=unprofiled, summary=summary,
        profiled=profiled, excluded_reuse_miss=reuse_miss, pooled_struo_samples=total,
        overlapping_pooled_cpu_attribution=pooled_cpu), indent=2)+"\n")
    print("PASS: 20 builds, nine matching output pairs plus two unpaired controls, 20 unprofiled boundaries; six settled-reuse profiles and one retained reuse miss")
    print(json.dumps(summary, indent=2))
    print(json.dumps(dict(struo_samples=total, overlapping_cpu=pooled_cpu), indent=2))


if __name__ == "__main__":
    main()
