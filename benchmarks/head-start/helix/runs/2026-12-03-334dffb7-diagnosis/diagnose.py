#!/usr/bin/env python3
"""Diagnostic runs only: same pinned executable, no product changes."""
import datetime
import gzip
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess

OUT = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location('helix_driver', OUT.parent / '2026-12-03-334dffb7-isolated-warm/run.py')
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)
driver.OUT = OUT
PERF = '/usr/lib/linux-tools-6.8.0-151/perf'
RAW_PERF = driver.REPO / '.amp/in/helix-diagnosis/profiles'
RAW_PERF.mkdir(parents=True, exist_ok=True)
(OUT / 'raw').mkdir()
assert driver.digest(driver.BINARY) == '5d749c3611ca4f76782e8a6365a7e46cda5bb74f82f89db7c30a7503bd28bf0d'
driver.save_json(OUT / 'meta.json', dict(binary_sha256=driver.digest(driver.BINARY),
    source_revision=driver.PIN, inherited_environment_sha256=hashlib.sha256(
        json.dumps(driver.ENV, sort_keys=True).encode()).hexdigest(),
    perf=PERF, method='cpu-clock:u at 99Hz, DWARF callgraph, 8192-byte stacks; raw stack memory excluded from exported evidence'))
leaf = driver.WORK / 'helix-term/src/commands.rs'
core = driver.WORK / 'helix-core/src/lib.rs'
config = driver.WORK / 'struo.toml'
originals = {p: p.read_bytes() for p in [leaf, core, config]}


def capture(sample):
    matches = []
    for path in (Path(driver.ENV['XDG_STATE_HOME']) / 'struo/logs').glob('*.log'):
        with path.open() as f:
            start = next((r for r in map(json.loads, f) if r.get('fields', {}).get('message') == 'session started'), None)
        if not start or start['fields'].get('command') != 'build':
            continue
        stamp = datetime.datetime.fromisoformat(start['timestamp'].replace('Z', '+00:00')).timestamp()
        if sample['started'] <= stamp <= sample['started'] + sample['seconds']:
            matches.append(path)
    assert len(matches) == 1, matches
    stem = f"{sample['scenario']}-{sample['round']}-struo.log.gz"
    (OUT / 'raw' / stem).write_bytes(gzip.compress(matches[0].read_bytes()))


def measured_pair(scenario, round_):
    result = driver.pair(scenario, round_)
    capture(next(s for s in reversed(driver.SAMPLES) if s['tool'] == 'struo'))
    return result


def profile(scenario):
    original_argv = driver.STRUO
    data = RAW_PERF / f'{scenario}.data'
    driver.STRUO = [PERF, 'record', '-e', 'cpu-clock:u', '-F', '99', '--call-graph', 'dwarf,8192',
                    '-o', str(data), '--'] + original_argv
    try:
        driver.measure(scenario, 1, 'struo', 1)
        capture(driver.SAMPLES[-1])
    finally:
        driver.STRUO = original_argv
    for name, flags in [('self', ['--no-children']), ('inclusive', ['--children'])]:
        with (OUT / f'{scenario}-perf-{name}.txt').open('wb') as f:
            subprocess.run([PERF, 'report', '-i', str(data), '--stdio', '--percent-limit', '0.5',
                            '--sort', 'dso,symbol', '--call-graph', 'none'] + flags,
                           stdout=f, stderr=subprocess.STDOUT, check=True)


try:
    measured_pair('diagnostic-prime', 1)
    for name, path in [('leaf', leaf), ('core', core)]:
        with path.open('ab') as f:
            f.write(f'\n// helix-diagnosis-profile-{name}-novel\n'.encode())
        profile(f'profile-{name}')
        path.write_bytes(originals[path])
        measured_pair(f'profile-{name}-restore', 1)
    for mode in ['on-before', 'off', 'on-after']:
        config.write_text('[local_execution_state]\nenabled = ' + ('false' if mode == 'off' else 'true') + '\nmax_size = "2GiB"\n')
        shutil.copy2(config, OUT / f'{mode}-struo.toml')
        measured_pair(f'{mode}-prime', 1)
        for name, path in [('leaf', leaf), ('core', core)]:
            for round_ in range(1, 6):
                with path.open('ab') as f:
                    f.write(f'\n// helix-diagnosis-{mode}-{name}-novel-{round_}\n'.encode())
                measured_pair(f'{mode}-{name}', round_)
            path.write_bytes(originals[path])
            measured_pair(f'{mode}-{name}-restore', 1)
finally:
    for path, original in originals.items():
        path.write_bytes(original)
    driver.summarize()
