#!/usr/bin/env python3
"""Verify the retained alternating pairs and regenerate their summary."""
import json
import statistics
from pathlib import Path

HERE = Path(__file__).resolve().parent
rows = {}
for variant in ('before', 'after'):
    samples = [json.loads(line) for line in (HERE / variant / 'samples.jsonl').read_text().splitlines()]
    assert len(samples) == 16, (variant, len(samples))
    for sample in samples:
        assert sample['exit'] == 0
        assert all(sample[key] for key in ('artifact_ok', 'commit_ok', 'semantic_ok', 'help_ok'))
        assert sample['actions'] == 845
        assert sample['actions_not_hit'] == (845 if sample['kind'] == 'seed' else
                                             0 if sample['case'] == 'no-change' else 16)
    rows[variant] = samples

summary = {}
for case in ('no-change', 'commit-term', 'commit-core'):
    pairs = {}
    cell = {}
    for variant in ('before', 'after'):
        samples = sorted((s for s in rows[variant] if s['kind'] == 'consumer' and s['case'] == case),
                         key=lambda s: s['round'])
        assert [s['round'] for s in samples] == [1, 2, 3, 4, 5]
        elapsed = [s['build_seconds'] + s['restore_seconds'] for s in samples]
        pairs[variant] = samples
        cell[variant] = dict(n=5, median_build=statistics.median(s['build_seconds'] for s in samples),
                             median_total=statistics.median(elapsed), range_total=[min(elapsed), max(elapsed)])
    ratios = []
    for before, after in zip(pairs['before'], pairs['after']):
        assert before['expected_commit'] == after['expected_commit']
        first, second = (before, after) if before['round'] % 2 else (after, before)
        assert first['started'] < second['started']
        for sample, variant in ((before, 'before'), (after, 'after')):
            folder = HERE / variant / 'raw' / f"r{sample['round']}-struo-{case}"
            assert (folder / 'build.log').exists()
        a = HERE / 'before/raw' / f"r{before['round']}-struo-{case}" / 'artifact.help'
        b = HERE / 'after/raw' / f"r{after['round']}-struo-{case}" / 'artifact.help'
        assert a.read_bytes() == b.read_bytes()
        ratios.append((after['build_seconds'] + after['restore_seconds']) /
                      (before['build_seconds'] + before['restore_seconds']))
    cell['median_paired_ratio'] = statistics.median(ratios)
    cell['after_wins'] = sum(r < 1 for r in ratios)
    cell['ratio_of_total_medians'] = cell['after']['median_total'] / cell['before']['median_total']
    summary[case] = cell
(HERE / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
print(json.dumps(summary, indent=2))
print('PASS: 32 builds, 15 alternating pairs, exact commits, help and action counts')
