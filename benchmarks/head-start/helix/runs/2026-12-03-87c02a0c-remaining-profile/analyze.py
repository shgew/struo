#!/usr/bin/env python3
"""Regenerate trace boundaries and overlapping sampled CPU attribution."""
from collections import Counter
import datetime
import gzip
import json
from pathlib import Path
import re
import subprocess

OUT = Path(__file__).resolve().parent
PERF = "/usr/lib/linux-tools-6.8.0-151/perf"


def save(name, value):
    (OUT / name).write_text(json.dumps(value, indent=2) + "\n")


def stacks(scenario):
    destination = OUT / f"{scenario}-stacks.txt.gz"
    if not destination.exists():
        raw = OUT.parents[4] / ".amp/in/helix-remaining-profile"
        with (OUT / f"{scenario}-script.stderr").open("wb") as error:
            perf = subprocess.Popen([PERF, "script", "-i", str(raw / f"{scenario}.data"),
                                     "-F", "comm,pid,tid,time,event,ip,sym,dso"],
                                    stdout=subprocess.PIPE, stderr=error)
            demangle = subprocess.Popen(["c++filt", "-s", "rust"], stdin=perf.stdout,
                                        stdout=subprocess.PIPE)
            perf.stdout.close()
            with gzip.open(destination, "wb") as file:
                for line in demangle.stdout:
                    file.write(line)
            assert demangle.wait() == perf.wait() == 0
    samples = []
    current = None
    for line in gzip.open(destination, "rt"):
        header = re.match(r"^(.*?)\s+(\d+)/(\d+)\s+([\d.]+): cpu-clock:u:", line)
        if header:
            if current:
                samples.append(current)
            current = dict(comm=header[1].strip(), pid=int(header[2]), time=float(header[4]), frames=[])
        elif line.startswith("\t"):
            assert current is not None
            current["frames"].append(re.sub(r"\[[0-9a-f]+\]", "", line.strip()))
    if current:
        samples.append(current)
    return samples


def analyze(scenario):
    rows = [json.loads(line) for line in gzip.open(OUT / "raw" / f"{scenario}-1-struo.log.gz", "rt")]
    timestamp = lambda row: datetime.datetime.fromisoformat(row["timestamp"].replace("Z", "+00:00")).timestamp()
    by_message = lambda message: [row for row in rows if row["fields"].get("message") == message]
    start = timestamp(by_message("session started")[0])
    end = timestamp(by_message("session finished")[-1])
    events = Counter()
    materializations = Counter()
    pending = {}
    commands = []
    for row in rows:
        fields = row["fields"]
        message = fields.get("message")
        if message == "materializing fresh directory snapshot privately":
            materializations[fields["path"]] += 1
        if message == "completed cacheable declared graph action":
            events[fields["cache"]] += 1
        if message in ["spawning local command", "local command finished"]:
            identifier = row["span"]["identifier"]
            if message == "spawning local command":
                assert identifier not in pending
                pending[identifier] = timestamp(row) - start
            else:
                commands.append(dict(identifier=identifier, start=pending.pop(identifier),
                                     end=timestamp(row) - start, duration_ms=fields["duration_ms"]))
    assert not pending
    assert max(materializations.values()) == 1
    assert events["hit"] + events["miss"] == 845
    expected = {"fresh": (845, 0), "leaf": (841, 4), "core": (837, 8)}[scenario]
    assert (events["hit"], events["miss"]) == expected
    assert len(commands) == expected[1]
    union = []
    for command in sorted(commands, key=lambda row: row["start"]):
        if union and command["start"] <= union[-1][1]:
            union[-1][1] = max(union[-1][1], command["end"])
        else:
            union.append([command["start"], command["end"]])
    expansions = by_message("expanded deferred graph")
    assert len(expansions) == 110
    samples = stacks(scenario)
    root_pid = next(sample["pid"] for sample in samples if sample["comm"] == "struo-directory")
    struo = [sample for sample in samples if sample["pid"] == root_pid]
    predicates = dict(
        graph_expansion=lambda text: "::AnalysisEngine>::expand_graph" in text,
        graph_application=lambda text: "::DeferredState>::apply_expansion" in text,
        scheduler_rebuild=lambda text: "::BuildState>::new" in text,
        cas_stream_encode=lambda text: "::store::stream::encode (" in text,
        output_check=lambda text: "::SourceDigestCache>::check_output" in text,
        output_description=lambda text: "::source_digest_cache::describe_output" in text,
        restore_prefetch=lambda text: "::outputs::prefetch::restore" in text)
    cpu = {}
    for name, predicate in predicates.items():
        matched = [sample for sample in struo if predicate("\n".join(sample["frames"]))]
        cpu[name] = dict(samples=len(matched), percent_all=100 * len(matched) / len(samples),
                         percent_struo=100 * len(matched) / len(struo))
    compression_callers = Counter()
    for sample in struo:
        for index, frame in enumerate(sample["frames"]):
            if predicates["cas_stream_encode"](frame):
                compression_callers["\n".join(sample["frames"][index:index + 6])] += 1
                break
    save(f"{scenario}-compression-callers.json", compression_callers.most_common(10))
    clock = json.loads((OUT / f"{scenario}-clock.json").read_text())
    offset = clock["realtime"] - clock["monotonic"]
    before_command = None if not commands else min(row["start"] for row in commands)
    pre_samples = [sample for sample in samples
                   if before_command is None or sample["time"] + offset < start + before_command]
    result = dict(session_seconds=end - start, before_first_command_seconds=before_command,
                  command_union_seconds=sum(end_ - start_ for start_, end_ in union),
                  commands=commands, hits_misses=dict(events), expansions=len(expansions),
                  first_expansion_seconds=timestamp(expansions[0]) - start,
                  last_expansion_seconds=timestamp(expansions[-1]) - start,
                  materializations=sum(materializations.values()), unique_paths=len(materializations),
                  all_user_cpu_samples=len(samples), struo_user_cpu_samples=len(struo),
                  pre_command_samples=len(pre_samples),
                  overlapping_cpu_attribution=cpu, commands_by_sample=Counter(s["comm"] for s in samples))
    if scenario != "fresh":
        html = (OUT / f"{scenario}-cargo-timing.html").read_text()
        units, _ = json.JSONDecoder().raw_decode(html.split("const UNIT_DATA = ", 1)[1])
        result["native_units"] = len(units)
        result["native_helix_units"] = [unit for unit in units if unit["name"].startswith("helix")]
    return result


def main():
    samples = json.loads((OUT / "artifact-checks.json").read_text())
    assert len(samples) == 5 and all(sample["status"] == 0 for sample in samples)
    for scenario in ["leaf", "core"]:
        for flag in ["version", "help"]:
            assert (OUT / "raw" / f"{scenario}-1-struo.{flag}").read_bytes() == (
                OUT / "raw" / f"{scenario}-1-cargo.{flag}").read_bytes()
    save("analysis.json", {scenario: analyze(scenario) for scenario in ["fresh", "leaf", "core"]})
    boundaries = {}
    for scenario in ["leaf", "core"]:
        values = []
        for round_ in range(1, 6):
            path = OUT / "unprofiled" / f"{scenario}-{round_}-candidate.log.gz"
            rows = [json.loads(line) for line in gzip.open(path, "rt")]
            start = next(row for row in rows if row["fields"].get("message") == "session started")
            first = next(row for row in rows if row["fields"].get("message") == "spawning local command")
            timestamp = lambda row: datetime.datetime.fromisoformat(row["timestamp"].replace("Z", "+00:00")).timestamp()
            values.append(timestamp(first) - timestamp(start))
        boundaries[scenario] = dict(seconds_before_first_command=values)
    save("unprofiled-boundaries.json", boundaries)
    print("PASS: five builds, two output pairs, action/materialization counts and sampled CPU analysis")


if __name__ == "__main__":
    main()
