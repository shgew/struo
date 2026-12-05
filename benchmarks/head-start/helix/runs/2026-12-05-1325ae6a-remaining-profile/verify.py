#!/usr/bin/env python3
"""Offline checks of the retained diagnostic, including excluded attempts."""
from collections import Counter
import gzip
import json
from pathlib import Path
import re
import statistics
import subprocess
import sys

HERE = Path(__file__).resolve().parent
before = json.loads((HERE / 'analysis.json').read_text())
subprocess.run([sys.executable, str(HERE / 'analyze.py')], check=True, stdout=subprocess.DEVNULL)
assert before == json.loads((HERE / 'analysis.json').read_text()), 'derived data differs'
samples = [json.loads(p.read_text()) for p in (HERE / 'raw').glob('*/sample.json')]
assert len(samples) == 14, len(samples)
for sample in samples:
    assert sample['exit'] == 0 and sample['artifact_ok']
    assert sample['artifact_version'] == 'helix 25.07.1 (d19f4436)'
    assert sample['actions'] == 845 and sample['missed'] == 0
    rows = [json.loads(line) for p in (HERE / 'raw' / sample['label']).glob('struo-logs/*.gz')
            for line in gzip.open(p, 'rt')]
    actions = [r['fields'] for r in rows if r.get('fields', {}).get('message') == 'completed cacheable declared graph action']
    assert len(actions) == 845 and all(a['cache'] == 'hit' for a in actions)
    messages = Counter(r.get('fields', {}).get('message') for r in rows)
    assert messages['materializing fresh directory snapshot privately'] == 548
    expected_memo = sample['memo'] and sample['label'] != 'profile-memo'
    assert messages['reused remembered deferred graph'] == (21 if expected_memo else 0)
    assert messages['expanded deferred graph'] == (0 if expected_memo else 21)
for variant in ['fresh', 'memo']:
    observations = [s for s in samples if re.fullmatch(r'r[123]-' + variant, s['label'])]
    assert len(observations) == 3
    assert statistics.median(s['seconds'] for s in observations) == before['timing'][variant]['median']
for label, key in [('profile-v2-memo', 'memo'), ('profile-v2-fresh', 'fresh'),
                   ('profile-confirm-memo', 'memo_confirmation')]:
    raw = HERE / 'raw' / label
    assert '# Total Lost Samples: 0' in (raw / 'perf-report.txt').read_text()
    count = len(re.findall(r'cpu-clock:u:', (raw / 'demangled-stacks.txt').read_text()))
    assert count == before['profiles'][key]['sample_count']
    report = re.search(r'Event count \(approx\.\): (\d+)', (raw / 'perf-report.txt').read_text())
    assert int(report[1]) / 1e9 == before['profiles'][key]['sampled_user_cpu_seconds']
for key in ['memo', 'memo_confirmation']:
    groups = before['profiles'][key]['inclusive_groups']
    assert groups['apply_expansion']['percent'] > 45
    assert groups['resource_pool']['percent'] < 5
assert (HERE / 'binary-stat-before-v2.txt').read_text() == (HERE / 'binary-stat-after-v2.txt').read_text()
seed = json.loads((HERE / 'samples.jsonl').read_text())
assert seed['exit'] == 0 and seed['artifact_ok'] and seed['commit_ok'] and seed['help_ok']
assert 'AssertionError' in (HERE / 'execution.log').read_text()
assert 'FileNotFoundError' in (HERE / 'system.log').read_text()
syscalls = (HERE / 'raw/syscalls-memo/syscalls.txt').read_text()
assert re.search(r'2751814\s+2751717\s+readlink', syscalls)
assert re.search(r'642698\s+46437\s+statx', syscalls)
print('PASS: 15 successful builds; six ordinary timing samples; three accepted CPU captures; '
      '845/845 hits and 548 materializations per consumer; excluded failures retained; '
      'derived medians, event counters, sample weights and binary-stat control match')
