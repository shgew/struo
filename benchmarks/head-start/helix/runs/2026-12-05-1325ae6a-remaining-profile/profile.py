#!/usr/bin/env python3
"""Caller-attributed CPU diagnostic of the pinned fresh-replay candidate."""
import gzip
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import time

HERE = Path(__file__).resolve().parent
PRIOR = HERE / 'inputs'
spec = importlib.util.spec_from_file_location('fresh', PRIOR / 'run.py')
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)
bench.HERE = HERE
bench.SEEDS = Path('/dev/shm/helix-remaining-profile/seeds')
MEMO = Path('/dev/shm/helix-remaining-profile/memo')
PERF = '/usr/lib/linux-tools-6.8.0-151/perf'


def observe(label, memo=False, profile=False, system=None):
    out = HERE / 'raw' / label
    out.mkdir(parents=True, exist_ok=False)
    bench.fresh('bench-base')
    start = time.monotonic()
    subprocess.check_call(['cp', '-a', str(bench.SEEDS / 'struo'), str(bench.CACHE['struo'])])
    if memo:
        (bench.WORK / '.struo').mkdir(exist_ok=True)
        subprocess.check_call(['cp', '-a', str(MEMO), str(bench.WORK / '.struo/analysis')])
    restore_seconds = time.monotonic() - start
    argv, env, artifact = bench.command('struo')
    assert hashlib.sha256(Path(argv[0]).read_bytes()).hexdigest() == json.loads((HERE / 'pins.json').read_text())['struo']
    if profile:
        argv = [PERF, 'record', '--no-buildid-cache', '-o', str(out / 'perf.data'), '-e', 'cpu-clock:u',
                '-F', '199', '--call-graph', 'dwarf,16384', '--', *argv]
    if system:
        if system in ['strace', 'syscalls']:
            options = ['-b', 'execve', '-e', 'trace=readlink,readlinkat,statx'] if system == 'syscalls' else []
            argv = ['/usr/bin/strace', '-f', '-c', *options, '-o', str(out / 'syscalls.txt'), '--', *argv]
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.monotonic()
    with (out / 'build.log').open('wb') as log:
        result = subprocess.run(argv, env=env, cwd=bench.WORK, stdout=log, stderr=subprocess.STDOUT)
    elapsed = time.monotonic() - start
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    version = subprocess.run([str(artifact), '--version'], capture_output=True, text=True)
    help_result = subprocess.run([str(artifact), '--help'], capture_output=True)
    commit = subprocess.check_output(['git', 'rev-parse', '--short=8', 'HEAD'], cwd=bench.WORK, text=True).strip()
    rows = []
    logs = out / 'struo-logs'
    logs.mkdir()
    for path in (bench.STATE / 'logs/struo/logs').glob('*.log'):
        rows.extend(json.loads(line) for line in path.open())
        with path.open('rb') as source, gzip.open(logs / (path.name + '.gz'), 'wb') as destination:
            shutil.copyfileobj(source, destination)
    messages = [row.get('fields', {}).get('message') for row in rows]
    actions, missed = bench.struo_actions()
    sample = dict(label=label, memo=memo, profiled=profile, seconds=elapsed,
                  system_diagnostic=system,
                  user_cpu_seconds=after.ru_utime - before.ru_utime,
                  system_cpu_seconds=after.ru_stime - before.ru_stime,
                  restore_seconds=restore_seconds, exit=result.returncode, actions=actions,
                  missed=missed, reused=messages.count('reused remembered deferred graph'),
                  expanded=messages.count('expanded deferred graph'),
                  artifact_version=version.stdout.strip(),
                  artifact_ok=version.returncode == 0 and commit in version.stdout and help_result.returncode == 0,
                  free_bytes=shutil.disk_usage(bench.ROOT).free)
    (out / 'sample.json').write_text(json.dumps(sample, indent=2) + '\n')
    print(json.dumps(sample), flush=True)
    assert sample['exit'] == 0 and sample['artifact_ok'] and actions == 845 and missed == 0, sample
    if memo:
        assert sample['reused'] == 21 and sample['expanded'] == 0, sample
    if profile:
        with (out / 'perf-report.txt').open('w') as report:
            subprocess.run([PERF, 'report', '-i', str(out / 'perf.data'), '--stdio', '--no-children',
                            '--percent-limit', '0.2', '--sort', 'dso,symbol', '--call-graph', 'none'],
                           stdout=report, stderr=subprocess.STDOUT, check=True)
        with (out / 'perf-stacks.txt').open('w') as report:
            subprocess.run([PERF, 'script', '-i', str(out / 'perf.data')], stdout=report, check=True)


if __name__ == '__main__':
    import sys
    if sys.argv[1:] == ['syscalls']:
        observe('syscalls-memo', memo=True, system='syscalls')
        sys.exit(0)
    if sys.argv[1:] == ['confirm']:
        observe('profile-confirm-memo', memo=True, profile=True)
        sys.exit(0)
    if sys.argv[1:] == ['system']:
        observe('time-v2-memo', memo=True, system='rusage')
        observe('strace-memo', memo=True, system='strace')
        sys.exit(0)
    if sys.argv[1:] == ['retry-profiles']:
        shutil.rmtree(MEMO)
        shutil.copytree(bench.WORK / '.struo/analysis', MEMO)
        for memo in [True, False]:
            observe('profile-v2-' + ('memo' if memo else 'fresh'), memo, profile=True)
        sys.exit(0)
    assert not (HERE / 'raw').exists()
    shutil.copyfile(PRIOR / 'pins.json', HERE / 'pins.json')
    (bench.STATE / 'config').mkdir(parents=True, exist_ok=True)
    bench.seed('struo')
    shutil.copytree(bench.WORK / '.struo/analysis', MEMO)
    for n in range(1, 4):
        order = [False, True] if n % 2 else [True, False]
        for memo in order:
            observe(f'r{n}-' + ('memo' if memo else 'fresh'), memo)
    for memo in [False, True]:
        observe('profile-' + ('memo' if memo else 'fresh'), memo, profile=True)
