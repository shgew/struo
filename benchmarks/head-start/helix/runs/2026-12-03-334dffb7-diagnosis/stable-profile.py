#!/usr/bin/env python3
"""Sample normal edit paths without perf's inherited-environment changes."""
import datetime
import gzip
import importlib.util
import json
from pathlib import Path
import subprocess

OUT = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location('helix_driver', OUT.parent / '2026-12-03-334dffb7-isolated-warm/run.py')
driver = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(driver)
driver.OUT = OUT
PERF = '/usr/lib/linux-tools-6.8.0-151/perf'
original_argv = driver.STRUO
original_native = driver.NATIVE
normalize = ['/usr/bin/env']
for key in ['PATH', 'PERF_BUILDID_DIR', 'PREFIX', 'DEBUGINFOD_URLS']:
    if key not in driver.ENV:
        normalize += ['-u', key]
normalize += [key + '=' + driver.ENV[key] for key in ['PATH', 'PERF_BUILDID_DIR', 'PREFIX', 'DEBUGINFOD_URLS'] if key in driver.ENV]
leaf = driver.WORK / 'helix-term/src/commands.rs'
core = driver.WORK / 'helix-core/src/lib.rs'
originals = {p: p.read_bytes() for p in [leaf, core]}
hashes = []


def metadata():
    return {str(p.relative_to(driver.WORK)): driver.digest(p)
            for name in ['core', 'term', 'view', 'tui', 'dap', 'lsp']
            for p in (driver.WORK / f'.struo/out/cargo_helix_{name}').glob('metadata/*.rmeta')}


def capture(sample):
    matches = []
    for path in (driver.STATE / 'logs/struo/logs').glob('*.log'):
        with path.open() as f:
            start = next((r for r in map(json.loads, f) if r.get('fields', {}).get('message') == 'session started'), None)
        if start and start['fields'].get('command') == 'build':
            stamp = datetime.datetime.fromisoformat(start['timestamp'].replace('Z', '+00:00')).timestamp()
            if sample['started'] <= stamp <= sample['started'] + sample['seconds']:
                matches.append(path)
    assert len(matches) == 1, matches
    data = matches[0].read_bytes()
    (OUT / 'raw' / f"{sample['scenario']}-{sample['round']}-struo.log.gz").write_bytes(gzip.compress(data))
    return [json.loads(line) for line in data.splitlines()]


try:
    driver.pair('normal-profile-prime', 1)
    capture(driver.SAMPLES[-1])
    for name, path in [('leaf', leaf), ('core', core)]:
        before = metadata()
        with path.open('ab') as f:
            f.write(f'\n// normal-profile-334dffb7-{name}-novel\n'.encode())
        data = driver.REPO / f'.amp/in/helix-diagnosis/profiles/normal-{name}.data'
        driver.NATIVE = [arg for arg in original_native if arg != '--quiet'] + ['-vv']
        driver.measure(f'normal-native-verbose-{name}', 1, 'cargo', 1)
        driver.NATIVE = original_native
        driver.STRUO = [PERF, 'record', '-e', 'cpu-clock:u', '-F', '99', '--call-graph',
                        'dwarf,8192', '-o', str(data), '--'] + normalize + original_argv
        driver.measure(f'normal-profile-{name}', 1, 'struo', 2)
        driver.STRUO = original_argv
        rows = capture(driver.SAMPLES[-1])
        assert any(r['fields'].get('message') == 'reused the settled graph' for r in rows)
        assert not any(r['fields'].get('message') == 'expanded deferred graph' for r in rows)
        receipts = [r['fields'] for r in rows if r['fields'].get('message') == 'build receipt requires validation']
        assert all(r['changed_environment'] == '[]' for r in receipts), receipts
        hashes.append(dict(edit=name, before=before, after=metadata()))
        for report, flags in [('self', ['--no-children']), ('inclusive', ['--children'])]:
            with (OUT / f'normal-profile-{name}-perf-{report}.txt').open('wb') as f:
                subprocess.run([PERF, 'report', '-i', str(data), '--stdio', '--percent-limit', '0.5',
                                '--sort', 'dso,symbol', '--call-graph', 'none'] + flags,
                               stdout=f, stderr=subprocess.STDOUT, check=True)
        path.write_bytes(originals[path])
        driver.pair(f'normal-profile-{name}-restore', 1)
        capture(driver.SAMPLES[-1])
finally:
    for path, original in originals.items():
        path.write_bytes(original)
    driver.save_json(OUT / 'normal-profile-samples.json', driver.SAMPLES)
    driver.save_json(OUT / 'normal-metadata-change-control.json', hashes)
