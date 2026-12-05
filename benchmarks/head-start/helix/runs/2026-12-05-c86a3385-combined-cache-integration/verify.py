#!/usr/bin/env python3
import json
import statistics
from pathlib import Path

HERE = Path(__file__).resolve().parent


def read(variant):
    return [json.loads(line) for line in (HERE / variant / 'samples.jsonl').read_text().splitlines()]


def describe(values):
    return {'n': len(values), 'median': statistics.median(values),
            'min': min(values), 'max': max(values)}


def total(row):
    return row['build_seconds'] + row['restore_seconds']


def cell(rows, tool, case):
    selected = [row for row in rows if row['kind'] == 'consumer'
                and row['tool'] == tool and row['case'] == case]
    assert sorted(row['round'] for row in selected) == [1, 2, 3, 4, 5]
    return sorted(selected, key=lambda row: row['round'])


before, after = read('before'), read('after')
assert len(before) == 16 and len(after) == 38
for row in before + after:
    assert row['exit'] == 0
    assert all(row[key] for key in ['artifact_ok', 'commit_ok', 'semantic_ok', 'help_ok'])
    if row['tool'] == 'mbx':
        assert row['disk_free_min_after'] > 5 * 1024**3
    if row['tool'] == 'struo' and row['case'] == 'no-change' and row['kind'] == 'consumer':
        assert row['actions'] > 0 and row['actions_not_hit'] == 0

summary = {'scope': 'Unpublished combined integration, fresh same-path local-cache consumers',
           'metric': 'unpack plus build seconds', 'cases': {}, 'seeds': [],
           'controls': [], 'verified_builds': len(before) + len(after)}
for case in ['no-change', 'commit-term', 'commit-core']:
    groups = {'before': cell(before, 'struo', case), 'after': cell(after, 'struo', case),
              'mbx': cell(after, 'mbx', case)}
    result = {name: {'total_seconds': describe([total(row) for row in rows]),
                     'build_seconds': describe([row['build_seconds'] for row in rows]),
                     'restore_seconds': describe([row['restore_seconds'] for row in rows])}
              for name, rows in groups.items()}
    for reference in ['before', 'mbx']:
        pairs = [total(candidate) / total(control)
                 for candidate, control in zip(groups['after'], groups[reference])]
        result['after_vs_' + reference] = {
            'median_paired_ratio': statistics.median(pairs),
            'ratio_of_medians': result['after']['total_seconds']['median'] /
                                result[reference]['total_seconds']['median'],
            'wins': sum(ratio < 1 for ratio in pairs), 'pairs': len(pairs)}
    helps, versions = set(), set()
    for name, rows in groups.items():
        for sample in rows:
            help_path = HERE / ('before' if name == 'before' else 'after') / 'raw' / (
                f"r{sample['round']}-{sample['tool']}-{case}") / 'artifact.help'
            helps.add(help_path.read_bytes())
            versions.add(sample['artifact_version'])
    assert len(helps) == len(versions) == 1
    summary['cases'][case] = result

for variant, rows in [('before', before), ('after', after)]:
    for row in rows:
        if row['kind'] == 'seed':
            summary['seeds'].append(dict(variant=variant, **row))

for case in ['semantic', 'semantic-revert']:
    controls = [row for row in after if row['case'] == case]
    assert sorted(row['tool'] for row in controls) == ['cargo', 'mbx', 'struo']
    helps = [(HERE / 'after/raw' / f'r0-{row["tool"]}-{case}' / 'artifact.help').read_bytes()
             for row in controls]
    assert helps[0] == helps[1] == helps[2]
    assert len({row['artifact_version'] for row in controls}) == 1
    summary['controls'].extend(controls)

(HERE / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
print(json.dumps(summary, indent=2))
