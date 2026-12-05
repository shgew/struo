"""Offline trace boundaries and overlapping, phase-correlated Struo CPU stacks."""
import collections
import datetime
import gzip
import hashlib
import json
from pathlib import Path
import re
import statistics

OUT = Path(__file__).resolve().parent
BUCKETS = {
    "dependency_inputs": "::BuildState>::dependency_inputs",
    "definition_inputs": "::state::definition_inputs::",
    "settled_reader": "::deferred_replay::reader::settled",
    "seed_key": "::deferred_replay::key",
    "resolution_cache": "::resolution_cache::",
    "graph_validation": "::workspace_validator::",
    "loading_freshness": "::loading::LoadingInputs>::validate_current",
    "source_position": "::source_digest_cache::persistence::stored_position",
    "source_persistence": "::source_digest_cache::persistence::",
    "scheduler_initialization": "::BuildState>::new",
    "cached_target": "::target_outcomes::",
    "json": "serde_json::",
    "starlark": "starlark::",
    "graph_target_clone": "GraphTarget as core::clone::Clone>::clone",
    "read_dependency": "::BuildState>::read_dependency",
    "path_map_lookup": "HashMap<alloc::string::String, struo::commands::graph::analysis::AvailableInput, rustc_hash::FxBuildHasher>>::get_mut",
    "analysis_key": "::AnalysisEngine>::analysis_key",
    "provider_fingerprint": "::SharedProvider>::fingerprint",
    "compile_prelude": "::engine::compile_prelude",
    "tracing": "tracing_subscriber",
    "blake3": "blake3",
    "sha256": "sha256",
    "zstd": "ZSTD_",
}


def trace(path):
    rows = [json.loads(line) for line in gzip.open(path, "rt")]
    messages = collections.defaultdict(list)
    stamp = lambda row: datetime.datetime.fromisoformat(row["timestamp"].replace("Z", "+00:00")).timestamp()
    pending, commands = {}, []
    for row in rows:
        message = row["fields"].get("message")
        messages[message].append(row)
        if message == "spawning local command":
            key = row["span"]["identifier"]
            assert key not in pending
            pending[key] = stamp(row)
        elif message == "local command finished":
            commands.append(dict(identifier=row["span"]["identifier"],
                                 start=pending.pop(row["span"]["identifier"]), end=stamp(row)))
    assert not pending and len(commands) == 4
    assert len(messages["session started"]) == len(messages["session finished"]) == 1
    start, end = stamp(messages["session started"][0]), stamp(messages["session finished"][0])
    union = []
    for command in sorted(commands, key=lambda value: value["start"]):
        if union and command["start"] <= union[-1][1]:
            union[-1][1] = max(union[-1][1], command["end"])
        else:
            union.append([command["start"], command["end"]])
    active = sum(right-left for left, right in union)
    derived = stamp(messages["reused the derived graph"][0]) if messages["reused the derived graph"] else None
    settled = stamp(messages["reused the settled graph"][0]) if messages["reused the settled graph"] else None
    steady = len(messages["reused the derived graph"]) == len(messages["reused the settled graph"]) == 1 and not messages["expanded deferred graph"]
    assert all(row["fields"].get("changed_environment", "[]") == "[]" for row in rows)
    metrics = dict(session=end-start, before_first=union[0][0]-start,
                   command_union=active, outside_commands=end-start-active,
                   gaps_tail=end-union[0][0]-active)
    if steady:
        metrics.update(through_derived=derived-start, derived_to_settled=settled-derived,
                       through_settled=settled-start, settled_to_first=union[0][0]-settled)
    return dict(start=start, end=end, derived=derived, settled=settled, steady=steady,
                expansions=len(messages["expanded deferred graph"]), commands=commands,
                union=union, metrics=metrics)


def samples(path):
    result, current = [], None
    for line in gzip.open(path, "rt"):
        header = re.match(r"^(.*?)\s+(\d+)/(\d+)\s+([\d.]+): cpu-clock:u:", line)
        if header:
            if current:
                result.append(current)
            current = dict(comm=header[1].strip(), pid=int(header[2]), tid=int(header[3]), time=float(header[4]), frames=[])
        elif line.startswith("\t"):
            assert current is not None
            frame = re.sub(r"^\s*[0-9a-f]+\s+", "", line.strip()).rsplit(" (", 1)[0]
            current["frames"].append(re.sub(r"\[[0-9a-f]+\]", "", frame))
    if current:
        result.append(current)
    roots = collections.Counter(row["pid"] for row in result if row["comm"] == "struo-post-repl")
    root = roots.most_common(1)[0][0]
    return [row for row in result if row["pid"] == root], root, len(result)


def phase(time, t):
    if any(abs(time-boundary) <= .001 for boundary in [t["start"], t["end"], t["derived"], t["settled"]] + [edge for pair in t["union"] for edge in pair]):
        return "within_1ms_boundary"
    if time < t["start"]:
        return "pre_session"
    if time > t["end"]:
        return "after_session"
    if time < t["derived"]:
        return "through_derived"
    if time < t["settled"]:
        return "derived_to_settled"
    if time < t["union"][0][0]:
        return "settled_to_first"
    if any(left <= time <= right for left, right in t["union"]):
        return "commands_running"
    return "gaps_tail"


def attribution(rows):
    count = len(rows)
    return {key: dict(samples=sum(needle in "\n".join(row["frames"]) for row in rows), denominator=count)
            for key, needle in BUCKETS.items()}


def main():
    observations = [json.loads(row) for row in (OUT / "samples.jsonl").read_text().splitlines()]
    assert len(observations) == 12 and all(row["status"] == 0 for row in observations)
    for scenario, i in [("prime", 1), ("revert", 1)] + [("leaf", i) for i in range(1, 5)]:
        for flag in ["version", "help"]:
            assert (OUT / "raw" / f"{scenario}-{i}-cargo.{flag}").read_bytes() == (OUT / "raw" / f"{scenario}-{i}-struo.{flag}").read_bytes()
    meta = json.loads((OUT / "meta.json").read_text())
    for name, expected in meta["harness_sha256"].items():
        assert hashlib.sha256((OUT / name).read_bytes()).hexdigest() == expected
    assert hashlib.sha256((OUT / "source.patch").read_bytes()).hexdigest() == meta["source_patch_sha256"]
    preflight = json.loads((OUT / "preflight.json").read_text())
    assert preflight["full_child_environment_equal"] and preflight["perf_matches_python_monotonic"]
    stamps = [float(match[2]) for match in re.finditer(r"(?m)^\s*(\d+)\s+([\d.]+): cpu-clock:u:", (OUT / "preflight-events.txt").read_text()) if int(match[1]) == preflight["child_clock"]["pid"]]
    assert len(stamps) == preflight["samples"] and min(stamps) == preflight["sample_min"] and max(stamps) == preflight["sample_max"]
    unprofiled = [trace(OUT / "unprofiled" / f"leaf-{i}-struo.log.gz") for i in range(1, 21)]
    assert all(row["steady"] for row in unprofiled)
    summaries = {key: dict(n=20, median=statistics.median(row["metrics"][key] for row in unprofiled),
                          minimum=min(row["metrics"][key] for row in unprofiled), maximum=max(row["metrics"][key] for row in unprofiled)) for key in unprofiled[0]["metrics"]}
    profiled, pooled, by_phase = [], [], collections.defaultdict(list)
    for i in range(1, 5):
        t = trace(OUT / "raw" / f"leaf-{i}-struo.log.gz")
        own, root, total = samples(OUT / f"leaf-{i}-struo-stacks.txt.gz")
        clock = json.loads((OUT / f"leaf-{i}-struo-clock.json").read_text())
        offset = clock["realtime"]-clock["monotonic"]
        drift = (clock["realtime_end"]-clock["monotonic_end"])-offset
        assert abs(drift) < .001
        assert own and all(clock["monotonic"]-.1 <= row["time"] <= clock["monotonic_end"]+.1 for row in own)
        if t["steady"]:
            for row in own:
                row["phase"] = phase(row["time"]+offset, t)
                by_phase[row["phase"]].append(row)
            pooled.extend(own)
        html = (OUT / f"leaf-{i}-cargo-timing.html").read_text()
        units, _ = json.JSONDecoder().raw_decode(html.split("const UNIT_DATA = ", 1)[1])
        assert len(units) == 3 and all(unit["name"] == "helix-term" for unit in units)
        for tool in ["cargo", "struo"]:
            assert "Total Lost Samples: 0" in gzip.open(OUT / f"leaf-{i}-{tool}-self.txt.gz", "rt").read()
        profiled.append(dict(round=i, steady=t["steady"], trace=t, root_pid=root,
                             struo_samples=len(own), all_samples=total, clock_offset_drift_seconds=drift,
                             native_units=units, overlapping_cpu=attribution(own)))
    frames = collections.Counter(frame for row in pooled for frame in set(row["frames"]) if "struo" in frame)
    phase_frames = {key: collections.Counter(frame for row in rows for frame in set(row["frames"]) if "struo" in frame).most_common(30) for key, rows in by_phase.items()}
    details = {}
    for key, needle in BUCKETS.items():
        matching = [row for row in pooled if needle in "\n".join(row["frames"])]
        details[key] = dict(samples=len(matching),
            phases=dict(collections.Counter(row["phase"] for row in matching)),
            first_frames=collections.Counter(row["frames"][0] for row in matching).most_common(20),
            recovered_application_callers=sum(any("struo" in frame for frame in row["frames"]) for row in matching),
            application_frames=collections.Counter(frame for row in matching for frame in set(row["frames"]) if "struo" in frame).most_common(30))
    result = dict(unprofiled=summaries, profiled=profiled, pooled_steady_struo_samples=len(pooled),
                  overlapping_cpu=attribution(pooled), top_application_frames=frames.most_common(40),
                  details=details, first_frames=collections.Counter(row["frames"][0] for row in pooled).most_common(40),
                  phases={key: dict(samples=len(rows), overlapping_cpu=attribution(rows), top_application_frames=phase_frames[key]) for key, rows in by_phase.items()},
                  limitations="Inclusive overlapping user-CPU samples, not additive percentages or wall-time attribution. Four profiles; reuse misses retained and classified separately; exclude1ms boundary windows from phase attribution. Larger65528-byte stack captures than the prior16KiB profiles; unknown/inlined frames still limit coverage. Raw captures use tmpfs without relocating the active CAS or compiler state.")
    validation = json.loads((OUT / "validation.json").read_text())
    assert validation["builds"] == 12 and validation["source_restored"] and validation["binary_unchanged"]
    (OUT / "analysis.json").write_text(json.dumps(result, indent=2)+"\n")
    print("PASS 12 builds, six matching output pairs,20 unprofiled boundaries, four CPU profiles with verified clock alignment")
    print("Steady rounds", [row["round"] for row in profiled if row["steady"]], "misses", [row["round"] for row in profiled if not row["steady"]])
    print(json.dumps(dict(unprofiled=summaries, samples=len(pooled), overlapping_cpu=result["overlapping_cpu"], phase_counts={key: len(rows) for key, rows in by_phase.items()}), indent=2))
    print("Top application frames", json.dumps(result["top_application_frames"][:15], indent=2))


if __name__ == "__main__":
    main()
