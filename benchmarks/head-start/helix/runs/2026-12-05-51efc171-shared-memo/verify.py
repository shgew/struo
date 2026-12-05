"""Verify retained samples and regenerate fresh-consumer medians, not p95."""
import collections
import gzip
import json
import statistics
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MAIN = ['no-change', 'commit-term', 'commit-core']
TOOLS = ['mbx', 'baseline', 'struo']


def main():
    rows = [json.loads(line) for line in (ROOT / 'samples.jsonl').read_text().splitlines()]
    seen = set()
    cells = collections.defaultdict(list)
    helps = collections.defaultdict(list)
    summary = {}
    for row in rows:
        key = row['kind'], row['tool'], row['case'], row['round']
        assert key not in seen, key
        seen.add(key)
        assert row['exit'] == 0 and all(row[k] for k in ['artifact_ok', 'commit_ok', 'semantic_ok', 'help_ok']), key
        assert row['build_seconds'] > 0 and row.get('restore_seconds', 0) >= 0, key
        directory = ROOT / 'raw' / (f"seed-{row['tool']}" if row['kind'] == 'seed' else f"r{row['round']}-{row['tool']}-{row['case']}")
        assert (directory / 'build.log').exists(), key
        helps[row['case']].append((directory / 'artifact.help').read_bytes())
        if row['tool'] == 'mbx':
            log = (directory / 'build.log').read_text()
            assert 'disk was under gc.min_free_size' not in log, key
            assert not any('under the ' in line and 'minimum' in line for line in log.splitlines()), key
            assert row['disk_free_before'] > 5 * 1024**3 + 1_000_000_000, key
            assert row['disk_free_min_after'] > 5 * 1024**3, key
        if row['tool'] in ['baseline', 'struo']:
            actions = missed = 0
            messages = collections.Counter()
            paths = collections.Counter()
            for log in (directory / 'struo-logs').glob('*.gz'):
                with gzip.open(log, 'rt') as file:
                    for line in file:
                        event = json.loads(line)
                        fields = event.get('fields', {})
                        message = fields.get('message')
                        messages[message] += 1
                        if message == 'completed cacheable declared graph action':
                            actions += 1
                            missed += fields.get('cache') != 'hit'
                        if message == 'materializing fresh directory snapshot privately':
                            paths[fields['path']] += 1
            assert (actions, missed) == (row['actions'], row['actions_not_hit']), key
            if row['kind'] == 'consumer' and row['case'] == 'no-change':
                assert actions > 0 and missed == 0, key
            summary[str(key)] = dict(actions=actions, misses=missed,
                materializations=sum(paths.values()), unique_materialized_paths=len(paths),
                expansions=messages['expanded deferred graph'])
        if row['round'] > 0 and row['case'] in MAIN:
            cells[row['tool'], row['case']].append(row)
    for values in helps.values():
        assert all(value == values[0] for value in values), 'help mismatch'
    result = {}
    for tool, cases in [(tool, MAIN) for tool in TOOLS] + [('cargo', ['no-change'])]:
        result[tool] = {}
        for case in cases:
            cell = cells[tool, case]
            assert len(cell) == 5 and {r['round'] for r in cell} == set(range(1, 6)), (tool, case)
            entry = dict(n=len(cell))
            for name, values in {
                'build': [r['build_seconds'] for r in cell],
                'restore': [r['restore_seconds'] for r in cell],
                'restore_plus_build': [r['build_seconds'] + r['restore_seconds'] for r in cell],
            }.items():
                entry[name] = dict(median=statistics.median(values), minimum=min(values), maximum=max(values))
            result[tool][case] = entry
    for case in ['semantic', 'semantic-revert']:
        assert {r['tool'] for r in rows if r['case'] == case} == {*TOOLS, 'cargo'}, case
    (ROOT / 'summary.json').write_text(json.dumps(result, indent=2) + '\n')
    (ROOT / 'trace-counts.json').write_text(json.dumps(summary, indent=2) + '\n')
    print(json.dumps(result, indent=2))
    print(f'PASS: {len(rows)} successful builds; 50 main observations; semantic change/revert, commit and help controls; cache-hit and replay counters; no disk-pressure evictions')


if __name__ == '__main__':
    main()
