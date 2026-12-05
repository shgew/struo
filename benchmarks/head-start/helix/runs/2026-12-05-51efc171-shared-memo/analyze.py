#!/usr/bin/env python3
"""Verify retained observations and regenerate the three-way summary."""
import gzip
import hashlib
import json
import statistics
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES = ['no-change', 'commit-term', 'commit-core']
TOOLS = ['baseline', 'struo', 'mbx']


def stats(values):
    return dict(n=len(values), median=statistics.median(values),
                minimum=min(values), maximum=max(values))


if __name__ == '__main__':
    rows = [json.loads(line) for line in (HERE / 'samples.jsonl').open()]
    assert len(rows) == 61, len(rows)
    assert all(row['exit'] == 0 and all(row[key] for key in
               ['artifact_ok', 'commit_ok', 'semantic_ok', 'help_ok']) for row in rows)
    controls = [json.loads(line) for line in (HERE / 'controls.jsonl').open()]
    assert len(controls) == 16 and all(row['ok'] for row in controls), controls
    for case in {row['case'] for row in rows}:
        directories = [f"seed-{row['tool']}" if row['kind'] == 'seed' else
                       f"r{row['round']}-{row['tool']}-{row['case']}"
                       for row in rows if row['case'] == case]
        help_checksums = {hashlib.sha256((HERE / 'raw' / directory / 'artifact.help').read_bytes()).hexdigest()
                          for directory in directories}
        assert len(help_checksums) == 1, (case, help_checksums)
    assert len(list((HERE / 'raw').glob('*/artifact.help'))) == 61
    ablation = HERE / 'memo-ablation'
    schedule = json.loads((ablation / 'schedule.json').read_text())
    ablation_rows = [json.loads(line) for line in (ablation / 'samples.jsonl').open()]
    assert len(ablation_rows) == len(schedule) == 6
    for row in ablation_rows:
        assert row['exit'] == 0 and all(row[key] for key in
                   ['artifact_ok', 'commit_ok', 'semantic_ok', 'help_ok'])
        assert row['actions'] == 845 and row['actions_not_hit'] == 0
        enabled = next(item['enabled'] for item in schedule if item['round'] == row['round'])
        directory = ablation / 'raw' / f"r{row['round']}-struo-no-change"
        expansions = 0
        for log in (directory / 'struo-logs').glob('*.gz'):
            for line in gzip.open(log, 'rt'):
                expansions += json.loads(line).get('fields', {}).get('message') == 'expanded deferred graph'
        assert expansions == (0 if enabled else 21), (row['round'], enabled, expansions)
    summary = {}
    for tool in TOOLS:
        summary[tool] = {}
        for case in CASES:
            cell = [row for row in rows if row['tool'] == tool and row['case'] == case
                    and row['kind'] == 'consumer' and row['round'] in range(1, 6)]
            assert {row['round'] for row in cell} == set(range(1, 6)), (tool, case)
            summary[tool][case] = {
                'build': stats([row['build_seconds'] for row in cell]),
                'unpack': stats([row['restore_seconds'] for row in cell]),
                'unpack_plus_build': stats([row['build_seconds'] + row['restore_seconds'] for row in cell]),
            }
    paired = {}
    for case in CASES:
        pairs = []
        for round_ in range(1, 6):
            cell = {row['tool']: row for row in rows if row['case'] == case
                    and row['kind'] == 'consumer' and row['round'] == round_}
            total = {tool: row['restore_seconds'] + row['build_seconds'] for tool, row in cell.items()}
            pairs.append(dict(round=round_, candidate_over_mbx=total['struo'] / total['mbx'],
                              candidate_over_main=total['struo'] / total['baseline']))
        paired[case] = dict(pairs=pairs, wins_over_mbx=sum(p['candidate_over_mbx'] < 1 for p in pairs),
                            ratio_of_medians_candidate_over_mbx=summary['struo'][case]['unpack_plus_build']['median'] /
                            summary['mbx'][case]['unpack_plus_build']['median'])
    (HERE / 'comparison-summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    (HERE / 'ratios.json').write_text(json.dumps(paired, indent=2) + '\n')
    print('| Scenario | Main build / total | Candidate build / total | mbx build / total |')
    print('| --- | ---: | ---: | ---: |')
    for case in CASES:
        cells = ['%.3f / %.3f s' % (summary[t][case]['build']['median'],
                                   summary[t][case]['unpack_plus_build']['median']) for t in TOOLS]
        print('| ' + case + ' | ' + ' | '.join(cells) + ' |')
    print('Verified 61 primary builds, six memo-ablation builds, 16 compatibility controls; help matches within each commit; n=5, no p95 claim.')
