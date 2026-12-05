#!/usr/bin/env python3
"""Recheck retained results and reconstruct acquisition execution occupancy."""
import collections
import datetime
import gzip
import json
from pathlib import Path

OUT = Path(__file__).resolve().parent


def stamp(row):
    return datetime.datetime.fromisoformat(row['timestamp'].replace('Z', '+00:00')).timestamp()


def union(intervals):
    merged = []
    for start, end in sorted(intervals):
        if merged and start <= merged[-1][1]:
            merged[-1][1] = max(end, merged[-1][1])
        else:
            merged.append([start, end])
    return sum(end - start for start, end in merged)


samples = [json.loads(line) for line in (OUT / 'samples.jsonl').read_text().splitlines()]
assert len({(r['scenario'], r['round'], r['tool']) for r in samples}) == len(samples)
assert all(r['status'] == 0 for r in samples)
groups = collections.defaultdict(dict)
for row in samples:
    stem = OUT / 'raw' / f"{row['scenario']}-{row['round']}-{row['tool']}"
    assert json.loads(stem.with_suffix('.json').read_text()) == row
    outputs = tuple(stem.with_suffix('.' + flag).read_bytes() for flag in ['version', 'help'])
    assert outputs[0].startswith(b'helix ') and outputs[1]
    groups[row['scenario'], row['round']][row['tool']] = outputs
paired = 0
for tools in groups.values():
    if len(tools) == 2:
        assert tools['cargo'] == tools['struo']
        paired += 1
metadata = json.loads((OUT / 'normal-metadata-change-control.json').read_text())
assert all(len(row['before']) == 6 and row['before'] == row['after'] for row in metadata)
phases = json.loads((OUT / 'phase-analysis.json').read_text())
normal = [r for r in phases['samples'] if r['scenario'] in ['leaf', 'core', 'normal-profile-leaf', 'normal-profile-core']]
assert len(normal) == 42
assert all(r['settled_reuses'] == 1 and r['deferred_expansions'] == 0 for r in normal)
assert all(all(f['changed_environment'] == '[]' for f in r['receipts']) for r in normal)
acquisition = {}
for scenario in ['diagnostic-clean', 'profile-clean']:
    row = next(r for r in phases['samples'] if r['scenario'] == scenario)
    sample = next(r for r in samples if r['scenario'] == scenario)
    first = sample['started'] + row['first_compiler_after_start']
    graph = sample['started'] + row['buckets']['graph_loading_validation']
    logs = [json.loads(line) for line in gzip.decompress((OUT / 'raw' / f'{scenario}-1-struo.log.gz').read_bytes()).splitlines()]
    intervals = collections.defaultdict(list)
    for event in logs:
        fields = event['fields']
        if fields.get('message') != 'finished declared action phases':
            continue
        identifier = fields.get('identifier', '')
        if identifier.startswith('fetch_response:'):
            kind = 'response'
        elif identifier.startswith('download:'):
            kind = 'archive'
        else:
            continue
        end = stamp(event)
        start = end - fields['execute_ms'] / 1000
        assert graph <= start <= end <= first
        intervals[kind].append([start, end])
    combined = union(intervals['response'] + intervals['archive'])
    acquisition[scenario] = dict(
        phases=row['buckets'], total_seconds=sample['seconds'],
        first_compiler_seconds=row['first_compiler_after_start'],
        compiler_commands=row['compiler_count'], local_commands=len(row['commands']),
        deferred_expansions=row['deferred_expansions'], action_results=row['action_results'],
        acquisition={kind: dict(count=len(value), execution_union_seconds=union(value),
                               summed_execution_seconds=sum(end - start for start, end in value))
                     for kind, value in intervals.items()},
        acquisition_execution_union_seconds=combined,
        preparation_without_acquisition_execution_seconds=first - graph - combined,
        method='Approximate execution intervals reconstructed from completion timestamp minus integer execute_ms. Occupancy is not exclusive network time; CPU/graph work may overlap.')
result = dict(successful_builds=len(samples), matching_version_help_pairs=paired,
              normal_settled_edit_logs=len(normal), unchanged_metadata_controls=2,
              clean=acquisition,
              unsupported='No new semantic-edit or full-editor controls; prior pinned benchmark retains semantic checks. Failed profiler attempts remain excluded from normal-edit conclusions.')
(OUT / 'diagnostic-check.json').write_text(json.dumps(result, indent=2) + '\n')
print(json.dumps(result, indent=2))
