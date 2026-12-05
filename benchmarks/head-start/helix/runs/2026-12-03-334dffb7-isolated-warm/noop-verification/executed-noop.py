#!/usr/bin/env python3
"""Check receipt reuse and retain logs before Struo's 100-session rotation."""
import datetime
import gzip
import json
from pathlib import Path
import run

run.OUT = Path(__file__).resolve().parent / 'noop-verification'
run.OUT.mkdir()
(run.OUT / 'raw').mkdir()
checks = []
for round_ in range(21):
    scenario = 'prime' if round_ == 0 else 'unchanged'
    run.pair(scenario, round_)
    sample = next(x for x in reversed(run.SAMPLES) if x['tool'] == 'struo')
    matches = []
    for path in (run.STATE / 'logs/struo/logs').glob('*.log'):
        with path.open() as f:
            first = json.loads(next(f))
        if first.get('fields', {}).get('command') != 'build':
            continue
        started = datetime.datetime.fromisoformat(first['timestamp'].replace('Z', '+00:00')).timestamp()
        if sample['started'] <= started <= sample['started'] + sample['seconds']:
            matches.append(path)
    assert len(matches) == 1, matches
    data = matches[0].read_bytes()
    (run.OUT / 'raw' / f'{scenario}-{round_}-struo.log.gz').write_bytes(gzip.compress(data))
    messages = [json.loads(line)['fields'].get('message') for line in data.splitlines()]
    receipt = 'reused unchanged build receipt' in messages
    checks.append(dict(round=round_, scenario=scenario, receipt_reused=receipt))
    if round_:
        assert receipt, checks[-1]
run.summarize()
run.save_json(run.OUT / 'receipts.json', checks)
