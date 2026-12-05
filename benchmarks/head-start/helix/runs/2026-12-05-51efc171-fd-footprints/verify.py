#!/usr/bin/env python3
"""Regenerate all paired summaries and check retained output evidence offline."""
import hashlib
import json
import statistics
from pathlib import Path

HERE = Path(__file__).resolve().parent
meta = json.loads((HERE / 'meta.json').read_text())
assert hashlib.sha256((HERE / 'inputs/candidate.patch').read_bytes()).hexdigest() == meta['source_patch_sha256']
for variant, name in [('before', 'struo-memo-51efc171'), ('after', 'struo-fd-footprints-51efc171')]:
    pins = json.loads((HERE / variant / 'pins.json').read_text())
    assert pins['struo'] == meta['binaries'][name]
    assert pins['mbx'] == meta['mbx_sha256']

all_rows = []
rows = {name: [] for name in ('before', 'after', 'mbx', 'cargo')}
for variant in ('before', 'after'):
    samples = [json.loads(line) for line in (HERE / variant / 'samples.jsonl').read_text().splitlines()]
    for sample in samples:
        tool = sample['tool'] if sample['tool'] != 'struo' else variant
        all_rows.append((variant, sample))
        rows[tool].append(sample)
        assert sample['exit'] == 0
        assert all(sample[key] for key in ('artifact_ok', 'commit_ok', 'semantic_ok', 'help_ok'))
        if sample['tool'] == 'struo':
            assert sample['actions'] == 845
            if sample['kind'] == 'seed':
                assert sample['actions_not_hit'] == 845
            elif sample['case'] in ('no-change', 'commit-term', 'commit-core'):
                assert sample['actions_not_hit'] == (0 if sample['case'] == 'no-change' else 16)
        if tool == 'mbx':
            assert sample['disk_free_min_after'] > 5 * 1024**3
        folder = (f"seed-{sample['tool']}" if sample['kind'] == 'seed' else
                  f"r{sample['round']}-{sample['tool']}-{sample['case']}")
        raw = HERE / variant / 'raw' / folder
        assert (raw / 'build.log').exists()
        sample['help'] = (raw / 'artifact.help').read_bytes()
    assert len(samples) == (16 if variant == 'before' else 38)
assert len(all_rows) == 54

summary = {}
for case in ('no-change', 'commit-term', 'commit-core'):
    selected = {}
    cell = {}
    for tool in ('before', 'after', 'mbx'):
        samples = sorted((s for s in rows[tool] if s['kind'] == 'consumer' and s['case'] == case),
                         key=lambda s: s['round'])
        assert [s['round'] for s in samples] == [1, 2, 3, 4, 5]
        selected[tool] = samples
        times = [s['build_seconds'] + s['restore_seconds'] for s in samples]
        cell[tool] = dict(n=5, median_build=statistics.median(s['build_seconds'] for s in samples),
                          median_total=statistics.median(times), range_total=[min(times), max(times)])
    for before, after, mbx in zip(selected['before'], selected['after'], selected['mbx']):
        assert before['expected_commit'] == after['expected_commit'] == mbx['expected_commit']
        assert before['help'] == after['help'] == mbx['help']
        first, middle, last = (before, after, mbx) if before['round'] % 2 else (mbx, after, before)
        assert first['started'] < middle['started'] < last['started']
    for other in ('before', 'mbx'):
        ratios = [(a['build_seconds'] + a['restore_seconds']) /
                  (b['build_seconds'] + b['restore_seconds'])
                  for a, b in zip(selected['after'], selected[other])]
        cell['after_vs_' + other] = dict(median_paired_ratio=statistics.median(ratios),
                                         wins=sum(r < 1 for r in ratios),
                                         ratio_of_medians=cell['after']['median_total'] / cell[other]['median_total'])
    summary[case] = cell

for case in ('semantic', 'semantic-revert'):
    controls = [s for _, s in all_rows if s['case'] == case]
    assert len(controls) == 3
    assert len({s['expected_commit'] for s in controls}) == 1
    assert all(s['help'] == controls[0]['help'] for s in controls)

for variant in ('before', 'after'):
    for mode in ('cpu', 'syscalls'):
        sample = json.loads((HERE / variant / 'diagnostics' / (mode + '-no-change') / 'sample.json').read_text())
        assert sample['exit'] == 0 and sample['artifact_ok']
        assert sample['actions'] == 845 and sample['missed'] == 0
(HERE / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
print(json.dumps(summary, indent=2))
print('PASS: 54 builds, 15 alternating triplets, semantic changes/reverts, matching commits/help, action counts, four separate profiles')
