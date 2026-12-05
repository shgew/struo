#!/usr/bin/env python3
"""Separate n=3 paired diagnostic of memo reuse, holding binary and seed fixed."""
import json
import statistics

import run

if __name__ == '__main__':
    parent = run.HERE
    run.HERE = parent / 'memo-ablation'
    run.HERE.mkdir(exist_ok=False)
    (run.HERE / 'pins.json').write_bytes((parent / 'pins.json').read_bytes())
    schedule = []
    for pair in range(1, 4):
        for enabled in ([True, False] if pair % 2 else [False, True]):
            schedule.append(dict(pair=pair, enabled=enabled, round=pair * 10 + (not enabled)))
    (run.HERE / 'schedule.json').write_text(json.dumps(schedule, indent=2) + '\n')
    for observation in schedule:
        run.ENV['STRUO_ANALYSIS_MEMO'] = '1' if observation['enabled'] else '0'
        run.observe('struo', 'no-change', observation['round'])
    rows = [json.loads(line) for line in (run.HERE / 'samples.jsonl').open()]
    assert len(rows) == 6 and all(row['exit'] == 0 for row in rows)
    enabled_rounds = {row['round'] for row in schedule if row['enabled']}
    summary = {}
    for mode, enabled in [('memo', True), ('disabled', False)]:
        cell = [row for row in rows if (row['round'] in enabled_rounds) == enabled]
        summary[mode] = dict(n=len(cell), build_median=statistics.median(
            row['build_seconds'] for row in cell), unpack_plus_build_median=statistics.median(
            row['build_seconds'] + row['restore_seconds'] for row in cell))
    (run.HERE / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    print(json.dumps(summary, indent=2))
