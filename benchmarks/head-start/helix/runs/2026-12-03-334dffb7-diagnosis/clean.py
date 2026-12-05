#!/usr/bin/env python3
"""Independent empty-state clean observations, with and without sampling."""
import datetime
import gzip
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
driver.STATE = driver.REPO / '.amp/in/helix-diagnosis/clean-state'
driver.WORK = driver.STATE / 'work'
PERF = '/usr/lib/linux-tools-6.8.0-151/perf'
DATA = driver.REPO / '.amp/in/helix-diagnosis/profiles/clean.data'
assert not (driver.WORK / '.struo').exists()
driver.STATE.mkdir(parents=True, exist_ok=True)
for key, name in [('CARGO_HOME', 'cargo'), ('XDG_CONFIG_HOME', 'config'),
                  ('XDG_CACHE_HOME', 'cache'), ('XDG_STATE_HOME', 'logs')]:
    driver.ENV[key] = str(driver.STATE / name)
if not driver.WORK.exists():
    driver.execute(['git', 'clone', '--quiet', '--no-hardlinks', str(driver.REPO / '.amp/in/helix-current/prepared'), str(driver.WORK)], driver.REPO)
assert driver.execute(['git', 'rev-parse', 'HEAD'], driver.WORK).decode().strip() == driver.HELIX
assert not driver.execute(['git', 'diff', 'HEAD'], driver.WORK)
driver.execute(['git', 'apply', str(OUT.parent / '2026-12-03-334dffb7-isolated-warm/setup.patch')], driver.WORK)
(driver.WORK / 'struo.toml').write_text('[local_execution_state]\nenabled = true\nmax_size = "2GiB"\n')
try:
    for scenario in ['diagnostic-clean', 'profile-clean']:
        for path in [driver.WORK / '.struo', driver.STATE / 'cache', driver.STATE / 'cargo']:
            if path.exists():
                shutil.rmtree(path)
        original_argv = driver.STRUO
        if scenario == 'profile-clean':
            normalize = ['/usr/bin/env']
            for key in ['PATH', 'PERF_BUILDID_DIR', 'PREFIX', 'DEBUGINFOD_URLS']:
                if key not in driver.ENV:
                    normalize += ['-u', key]
            normalize += [key + '=' + driver.ENV[key] for key in ['PATH', 'PERF_BUILDID_DIR', 'PREFIX', 'DEBUGINFOD_URLS'] if key in driver.ENV]
            driver.STRUO = [PERF, 'record', '-e', 'cpu-clock:u', '-F', '99', '--call-graph',
                            'dwarf,8192', '-o', str(DATA), '--'] + normalize + original_argv
        driver.measure(scenario, 1, 'struo', 1)
        driver.STRUO = original_argv
        logs = list((driver.STATE / 'logs/struo/logs').glob('*.log'))
        selected = []
        sample = driver.SAMPLES[-1]
        for path in logs:
            with path.open() as f:
                start = next((r for r in map(json.loads, f) if r.get('fields', {}).get('message') == 'session started'), None)
            if start and start['fields'].get('command') == 'build':
                stamp = datetime.datetime.fromisoformat(start['timestamp'].replace('Z', '+00:00')).timestamp()
                if sample['started'] <= stamp <= sample['started'] + sample['seconds']:
                    selected.append(path)
        assert len(selected) == 1, selected
        (OUT / 'raw' / f'{scenario}-1-struo.log.gz').write_bytes(gzip.compress(selected[0].read_bytes()))
    for name, flags in [('self', ['--no-children']), ('inclusive', ['--children'])]:
        with (OUT / f'profile-clean-perf-{name}.txt').open('wb') as f:
            subprocess.run([PERF, 'report', '-i', str(DATA), '--stdio', '--percent-limit', '0.5',
                            '--sort', 'dso,symbol', '--call-graph', 'none'] + flags,
                           stdout=f, stderr=subprocess.STDOUT, check=True)
finally:
    driver.save_json(OUT / 'clean-samples.json', driver.SAMPLES)
