#!/usr/bin/env python3
"""Separate fresh-consumer timings and CPU/syscall diagnostics."""
import gzip
import hashlib
import importlib.util
import json
import resource
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('bench', HERE / 'inputs/run.py')
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)
variant, mode = sys.argv[1:3]
bench.HERE = HERE / variant
bench.HERE.mkdir(exist_ok=True)
bench.SEEDS = Path('/dev/shm/helix-hidden-tickers') / ('before' if variant == 'quiet' else variant)
bench.STRUO = str(bench.ROOT / ('struo-memo-51efc171' if variant in ('before', 'quiet') else 'struo-hidden-tickers-51efc171'))
if variant == 'quiet':
    original_command = bench.command
    def quiet_command(tool):
        argv, env, artifact = original_command(tool)
        return [argv[0], '--quiet', *argv[1:]], env, artifact
    bench.command = quiet_command
pins = json.loads((HERE / 'inputs/pins.json').read_text())
pins['struo'] = hashlib.sha256(Path(bench.STRUO).read_bytes()).hexdigest()
pinfile = bench.HERE / 'pins.json'
if pinfile.exists():
    assert json.loads(pinfile.read_text()) == pins
else:
    pinfile.write_text(json.dumps(pins, indent=2) + '\n')

if mode == 'seed':
    bench.seed('struo')
elif mode == 'observe':
    bench.observe('struo', sys.argv[3], int(sys.argv[4]))
elif mode == 'seed-mbx':
    bench.seed('mbx')
elif mode == 'observe-mbx':
    bench.observe('mbx', sys.argv[3], int(sys.argv[4]))
elif mode == 'observe-cargo':
    bench.observe('cargo', sys.argv[3], int(sys.argv[4]))
else:
    case = sys.argv[3] if len(sys.argv) > 3 else 'no-change'
    out = bench.HERE / 'diagnostics' / f'{mode}-{case}'
    out.mkdir(parents=True, exist_ok=False)
    bench.fresh(bench.CASES[case])
    bench.CACHE['struo'].mkdir()
    subprocess.run(['tar', '--use-compress-program=zstd', '-xf',
                    str(bench.SEEDS / 'struo.tar.zst'), '-C', str(bench.CACHE['struo'])], check=True)
    argv, env, artifact = bench.command('struo')
    if mode == 'cpu':
        argv = ['/usr/lib/linux-tools-6.8.0-151/perf', 'record', '--no-buildid-cache',
                '-o', str(out / 'perf.data'), '-e', 'cpu-clock:u', '-F', '199',
                '--call-graph', 'dwarf,16384', '--', *argv]
    elif mode == 'syscalls':
        argv = ['strace', '-f', '-c', '-b', 'execve', '-e',
                'trace=readlink,readlinkat,statx,openat,close,futex,clone,clone3',
                '-o', str(out / 'syscalls.txt'), '--', *argv]
    elif mode == 'threads':
        argv = ['strace', '-f', '-k', '-b', 'execve', '-e', 'trace=clone,clone3',
                '-o', str(out / 'threads.txt'), '--', *argv]
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.monotonic()
    with (out / 'build.log').open('wb') as log:
        status = subprocess.run(argv, env=env, cwd=bench.WORK, stdout=log, stderr=subprocess.STDOUT).returncode
    elapsed = time.monotonic() - start
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    version = subprocess.run([str(artifact), '--version'], capture_output=True, text=True)
    help_result = subprocess.run([str(artifact), '--help'], capture_output=True)
    actions, missed = bench.struo_actions()
    sample = dict(variant=variant, mode=mode, case=case, seconds=elapsed, exit=status,
                  user_cpu=after.ru_utime-before.ru_utime, system_cpu=after.ru_stime-before.ru_stime,
                  actions=actions, missed=missed, version=version.stdout.strip(), artifact_ok=
                  version.returncode == 0 and help_result.returncode == 0 and 'helix' in version.stdout)
    logs = out / 'struo-logs'
    logs.mkdir()
    for path in (bench.STATE / 'logs/struo/logs').glob('*.log'):
        with path.open('rb') as source, gzip.open(logs / (path.name + '.gz'), 'wb') as destination:
            shutil.copyfileobj(source, destination)
    (out / 'sample.json').write_text(json.dumps(sample, indent=2) + '\n')
    print(json.dumps(sample), flush=True)
    assert status == 0 and sample['artifact_ok'] and actions == 845
    assert missed == (0 if case == 'no-change' else 16)
    if mode == 'cpu':
        with (out / 'stacks.txt').open('w') as destination:
            perf = subprocess.Popen(['/usr/lib/linux-tools-6.8.0-151/perf', 'script', '-i', str(out / 'perf.data')], stdout=subprocess.PIPE)
            subprocess.run(['c++filt', '-s', 'rust'], stdin=perf.stdout, stdout=destination, check=True)
            perf.stdout.close()
            assert perf.wait() == 0
