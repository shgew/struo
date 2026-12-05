#!/usr/bin/env python3
"""Check retained observations independently of the timing driver."""
import collections
import gzip
import json
from pathlib import Path
import statistics
import sys

out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent
samples = [json.loads(line) for line in (out / 'samples.jsonl').read_text().splitlines()]
assert len(samples) == 35
assert all(row['status'] == 0 and row['seconds'] > 0 for row in samples)
validation = json.loads((out / 'validation.json').read_text())
assert all(validation[key] is True for key in ['paired_outputs_match', 'semantic_change_and_revert', 'seed_unchanged'])
artifacts = json.loads((out / 'artifact-checks.json').read_text())
assert len(artifacts) == len(samples) and all(len(row['artifact_sha256']) == 64 for row in artifacts)
pairs = collections.defaultdict(dict)
summary = {}
cache = []
for row in samples:
    scenario, round_, tool = (row[key] for key in ['scenario', 'round', 'tool'])
    stem = out / 'raw' / f'{scenario}-{round_}-{tool}'
    outputs = tuple(stem.with_suffix('.' + flag).read_bytes() for flag in ['version', 'help'])
    assert outputs[0].startswith(b'helix-cache-probe ' if scenario == 'semantic' else b'helix ')
    if scenario != 'seed':
        pairs[scenario, round_][tool] = outputs
    if tool != 'struo':
        continue
    counts = collections.Counter()
    messages = collections.Counter()
    misses = []
    with gzip.open(stem.with_suffix('.log.gz'), 'rt') as file:
        for line in file:
            event = json.loads(line)
            fields = event['fields']
            messages[fields.get('message')] += 1
            if fields.get('message') == 'completed cacheable declared graph action':
                counts[fields['cache']] += 1
                if fields['cache'] == 'miss':
                    misses.append(dict(target=fields['target'], identifier=fields['identifier']))
    assert messages['filesystem change tracker snapshot failed; falling back to full validation'] == 0
    assert counts['hit'] + counts['miss'] > 0 and set(counts) <= {'hit', 'miss'}
    cache.append(dict(scenario=scenario, round=round_, actions=dict(counts), misses=misses,
                      spawned_commands=messages['spawning local command']))
assert len(pairs) == 17
assert all(set(tools) == {'cargo', 'struo'} and tools['cargo'] == tools['struo'] for tools in pairs.values())
for scenario in ['seed', 'fresh', 'leaf', 'core', 'semantic', 'revert']:
    for tool in ['cargo', 'struo']:
        values = [row['seconds'] for row in samples if (row['scenario'], row['tool']) == (scenario, tool)]
        if not values:
            assert (scenario, tool) == ('seed', 'cargo')
            continue
        assert len(values) == (5 if scenario in ['fresh', 'leaf', 'core'] else 1)
        summary.setdefault(scenario, {})[tool] = dict(n=len(values), median=statistics.median(values),
                                                    minimum=min(values), maximum=max(values))
assert {'restored': summary} == json.loads((out / 'summary.json').read_text())
(out / 'accepted-summary.json').write_text(json.dumps({'restored': summary}, indent=2) + '\n')
(out / 'check.json').write_text(json.dumps(dict(successful_builds=35, paired_version_help_checks=17,
    semantic_change_and_revert=True, unchanged_seed_manifest_verified_by_driver=True,
    cache_actions=cache, summary_reproduced=True), indent=2) + '\n')
print('Verified 35 successful builds, 17 matching version/help pairs, semantic change/revert, seed check and exact summary')
for scenario in ['fresh', 'leaf', 'core']:
    cargo, struo = (summary[scenario][tool]['median'] for tool in ['cargo', 'struo'])
    print(f'{scenario}: n=5/tool Cargo {cargo:.6f}s / Struo {struo:.6f}s; ratio of medians {struo/cargo:.6f}')
for row in cache:
    print(row['scenario'], row['round'], row['actions'], 'commands', row['spawned_commands'])
