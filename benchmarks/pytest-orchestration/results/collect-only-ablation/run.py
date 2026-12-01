import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import sys
import tempfile
import time

directory = Path(__file__).resolve().parent
env = {**os.environ, 'PYTEST_DISABLE_PLUGIN_AUTOLOAD': '1', 'PYTHONHASHSEED': '0', 'PYTHONDONTWRITEBYTECODE': '1'}
orders = [('before', 'after', 'native'), ('after', 'native', 'before'), ('native', 'before', 'after'),
          ('after', 'before', 'native'), ('before', 'native', 'after'), ('native', 'after', 'before')]
with tempfile.TemporaryDirectory() as tmp, (directory / 'stage-samples.jsonl').open('w') as evidence:
    root = Path(tmp)
    (root / 'tests').mkdir()
    commands = {arm: [sys.executable, str(directory / f'{arm}.py'), '--struo-target', 'tests', '--struo-paths',
                      'paths.json', '--struo-results', f'out/{arm}.json', '--struo-native-results', f'out/{arm}-native.json',
                      '--struo-inventory', '--', '-q'] for arm in ('before', 'after')}
    commands['native'] = [sys.executable, '-m', 'pytest', '-q', '--collect-only', 'tests']
    for count in (25, 15000):
        for file in (root / 'tests').glob('*.py'):
            file.unlink()
        paths = []
        expected = []
        for i in range(5 if count == 25 else 30):
            path = f'tests/test_{i:03}.py'
            paths.append(path)
            batch = count // (5 if count == 25 else 30)
            (root / path).write_text(f'import pytest\n@pytest.mark.parametrize("n", range({batch}))\ndef test_case(n):\n    raise AssertionError("collect-only executed a test")\n')
            expected += [f'{path}::test_case[{n}]' for n in range(batch)]
        (root / 'paths.json').write_text(json.dumps({'sources': paths, 'coverage': []}))
        results = {arm: [] for arm in commands}
        for i in range(21):
            for arm in orders[i % len(orders)]:
                started = time.perf_counter_ns()
                run = subprocess.run(commands[arm], env=env, cwd=root, capture_output=True)
                ns = time.perf_counter_ns() - started
                assert run.returncode == 0, run.stdout + run.stderr
                actual = re.findall(r'^tests/.+::test_case\[\d+\]$', run.stdout.decode(), re.MULTILINE)
                assert sorted(actual) == sorted(expected)
                if arm != 'native':
                    inv = json.loads((root / f'out/{arm}.json').read_bytes())
                    assert inv['units'] == sorted(f'tests::{x}' for x in expected)
                if i:
                    results[arm].append(ns / 1e6)
                    evidence.write(json.dumps(dict(count=count, pair=i, arm=arm, ns=ns)) + '\n')
        for arm, values in results.items():
            print(count, arm, round(statistics.median(values), 3), round(sorted(values)[18], 3), flush=True)
