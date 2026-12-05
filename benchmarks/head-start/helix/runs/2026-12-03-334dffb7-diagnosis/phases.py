#!/usr/bin/env python3
"""Additive elapsed occupancy from existing event boundaries, not CPU attribution."""
import collections
import datetime
import gzip
import json
from pathlib import Path
import statistics

OUT = Path(__file__).resolve().parent


def stamp(row):
    return datetime.datetime.fromisoformat(row['timestamp'].replace('Z', '+00:00')).timestamp()


def phases(sample, log):
    rows = [json.loads(line) for line in gzip.decompress(log.read_bytes()).splitlines()]
    graph = [stamp(r) for r in rows if r['fields'].get('message') == 'building graph target through Starlark analysis'
             and r['fields'].get('target') == 'cargo_helix_term_bin_hx']
    starts = {}
    commands = []
    for row in rows:
        fields = row['fields']
        message = fields.get('message')
        if message not in ['spawning local command', 'local command finished']:
            continue
        span = row.get('span', {})
        identifier = span.get('identifier', '')
        key = (span.get('target'), identifier, span.get('action_index'))
        if message == 'spawning local command':
            assert key not in starts, key
            starts[key] = stamp(row)
        else:
            assert key in starts, key
            commands.append(dict(identifier=identifier, target=key[0],
                                 start=starts.pop(key), end=stamp(row), program=fields.get('program')))
    assert not starts, starts
    compilers = [c for c in commands if c['identifier'].endswith((':rustc', ':build-script-rustc'))]
    if not compilers:
        return None
    assert graph, sample
    first = min(c['start'] for c in compilers)
    last = max(c['end'] for c in compilers)
    assert sample['started'] <= graph[0] <= first <= last <= sample['started'] + sample['seconds'] + .001
    union = []
    for c in sorted(compilers, key=lambda c: c['start']):
        if union and c['start'] <= union[-1][1]:
            union[-1][1] = max(union[-1][1], c['end'])
        else:
            union.append([c['start'], c['end']])
    compiler_union = sum(end - start for start, end in union)
    bucket = dict(graph_loading_validation=graph[0] - sample['started'],
                  preparation_before_first_compiler=first - graph[0],
                  compiler_wrapper_union=compiler_union,
                  inter_compiler_gaps=last - first - compiler_union,
                  after_last_compiler=sample['started'] + sample['seconds'] - last)
    assert abs(sum(bucket.values()) - sample['seconds']) < .001
    messages = collections.Counter(r['fields'].get('message') for r in rows)
    receipts = [r['fields'] for r in rows if r['fields'].get('message') == 'build receipt requires validation']
    cache = collections.Counter(r['fields'].get('cache') for r in rows
                                if r['fields'].get('message') == 'completed cacheable declared graph action')
    return dict(scenario=sample['scenario'], round=sample['round'], seconds=sample['seconds'],
                buckets=bucket, compiler_count=len(compilers), commands=commands,
                first_compiler_after_start=first - sample['started'],
                settled_reuses=messages['reused the settled graph'], receipts=receipts,
                deferred_expansions=messages['expanded deferred graph'], action_results=dict(cache))


all_rows = []
for run in [OUT.parent / '2026-12-03-334dffb7-isolated-warm', OUT]:
    for sample in map(json.loads, (run / 'samples.jsonl').read_text().splitlines()):
        log = run / 'raw' / f"{sample['scenario']}-{sample['round']}-struo.log.gz"
        if sample['tool'] == 'struo' and log.exists():
            row = phases(sample, log)
            if row:
                row['population'] = run.name
                all_rows.append(row)
summaries = {}
for population, scenario in sorted({(r['population'], r['scenario']) for r in all_rows}):
    selected = [r for r in all_rows if (r['population'], r['scenario']) == (population, scenario)]
    median = statistics.median(r['seconds'] for r in selected)
    summaries[f'{population}/{scenario}'] = dict(n=len(selected), median_seconds=median,
        median_buckets={k: statistics.median(r['buckets'][k] for r in selected) for k in selected[0]['buckets']},
        representative=min(selected, key=lambda r: abs(r['seconds'] - median)))
(OUT / 'phase-analysis.json').write_text(json.dumps(dict(samples=all_rows, summaries=summaries), indent=2) + '\n')
for key, value in summaries.items():
    if key.endswith(('/leaf', '/core', '/profile-leaf', '/profile-core', '/diagnostic-clean', '/profile-clean')):
        print(key, json.dumps(value['representative']))
