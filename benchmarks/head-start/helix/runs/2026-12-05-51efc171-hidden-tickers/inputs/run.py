#!/usr/bin/env python3
"""Fresh-consumer shared-cache comparison of Struo and mbx 2.0.0 on Helix.

Every observation starts like a fresh CI runner: a new clone at one fixed
path, no build outputs, and an empty tool cache. The tool's seed snapshot is
then unpacked (timed separately, from a zstd archive in RAM) and the build is timed. Plain Cargo
with no cache is the reference. Usage:

  run.py seed TOOL            # first build into an empty cache, then snapshot
  run.py round N              # one round: every tool and case, alternating order
"""
import gzip, hashlib, json, os, shutil, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = Path('/home/user/fresh-cache-bench')
SOURCE = ROOT / 'source'
WORK = ROOT / 'work'
CACHE = {tool: ROOT / ('cache-' + tool) for tool in ['mbx', 'struo', 'baseline']}
SEEDS = Path('/dev/shm/fresh-cache-bench/memo-seeds')
STATE = ROOT / 'state'
MBX = '/dev/shm/fresh-cache-bench/mbx-bin/mbx'
STRUO = str(ROOT / 'struo-memo-51efc171')
BASELINE = str(ROOT / 'struo-main-51efc171')
TARGET = 'cargo_helix_term_bin_hx'
CASES = {'no-change': 'bench-base', 'commit-term': 'bench-edit-term', 'commit-core': 'bench-edit-core'}
CASES.update({'semantic': 'bench-semantic', 'semantic-revert': 'bench-semantic-revert'})
CARGO_ARGS = ['build', '--locked', '-p', 'helix-term', '--bin', 'hx']

ENV = {k: v for k, v in os.environ.items()
       if not k.startswith(('CARGO_PROFILE_', 'CARGO_BUILD_', 'CARGO_TARGET_', 'STRUO_', 'MBX_', 'MISE_'))}
for key in ['CARGO_INCREMENTAL', 'RUSTFLAGS', 'RUSTDOCFLAGS', 'CARGO_ENCODED_RUSTFLAGS',
            'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'LD_PRELOAD', 'GITHUB_ACTIONS']:
    ENV.pop(key, None)
ENV.update(PATH='/home/user/.cargo/bin:/usr/local/bin:/usr/bin:/bin',
           CARGO_HOME='/home/user/helix-benchmark-state/cargo', RUSTUP_TOOLCHAIN='1.100.1', CI='true',
           CARGO_NET_OFFLINE='true', XDG_CONFIG_HOME=str(STATE / 'config'))


def du(*paths):
    """Bytes on disk, counting hard-linked files once across all paths."""
    paths = [str(p) for p in paths if p.exists()]
    if not paths:
        return 0
    out = subprocess.check_output(['du', '-scb', *paths]).decode().splitlines()
    return int(out[-1].split()[0])


def free(path):
    return shutil.disk_usage(path).free


def remove(path):
    """mbx leaves read-only directories behind; a partial removal must fail loudly."""
    if path.exists():
        subprocess.check_call(['chmod', '-R', 'u+w', str(path)])
        shutil.rmtree(path)
    assert not path.exists(), path


def fresh(branch):
    for p in [WORK, *CACHE.values(), STATE / 'logs']:
        remove(p)
    subprocess.check_call(['git', '-c', 'advice.detachedHead=false', 'clone', '--quiet',
                           '--branch', branch, str(SOURCE), str(WORK)])


def command(tool):
    env = dict(ENV, XDG_STATE_HOME=str(STATE / 'logs'))
    if tool == 'mbx':
        env['MBX_CACHE_DIR'] = str(CACHE['mbx'])
        return [MBX, *CARGO_ARGS], env, WORK / 'target/debug/hx'
    if tool in ['struo', 'baseline']:
        env.update(XDG_CACHE_HOME=str(CACHE[tool]), STRUO_CACHE_PROVIDER='local')
        binary = BASELINE if tool == 'baseline' else STRUO
        return [binary, '-C', str(WORK), 'build', TARGET], env, WORK / f'.struo/out/{TARGET}/hx'
    return ['cargo', *CARGO_ARGS], env, WORK / 'target/debug/hx'


def struo_actions():
    """(actions, non-hit actions) from the build's session log."""
    total = missed = 0
    for path in (STATE / 'logs/struo/logs').glob('*.log'):
        for line in path.open():
            row = json.loads(line)
            if row.get('fields', {}).get('message') == 'completed cacheable declared graph action':
                total += 1
                missed += row['fields'].get('cache') != 'hit'
    return total, missed


def build(tool, kind, case, round_, out):
    argv, env, artifact = command(tool)
    if tool in ['mbx', 'baseline', 'struo']:
        expected = json.loads((HERE / 'pins.json').read_text())[tool]
        with open(argv[0], 'rb') as binary:
            assert hashlib.file_digest(binary, 'sha256').hexdigest() == expected, tool
    free_before = free(WORK.parent)
    assert free_before > 900_000_000, ('disk guard', free_before)
    if tool == 'mbx':
        assert free_before > 5 * 1024**3 + 1_000_000_000, ('mbx default free-space headroom', free_before)
    start = time.time()
    timer = time.monotonic()
    with (out / 'build.log').open('wb') as log:
        status = subprocess.call(argv, cwd=WORK, env=env, stdout=log, stderr=subprocess.STDOUT)
    seconds = time.monotonic() - timer
    sample = dict(tool=tool, kind=kind, case=case, round=round_, started=start,
                  build_seconds=round(seconds, 3), exit=status)
    check = subprocess.run([str(artifact), '--version'], capture_output=True, text=True) \
        if artifact.exists() else None
    sample['artifact_ok'] = bool(check and check.returncode == 0 and check.stdout.startswith('helix'))
    sample['artifact_version'] = check.stdout.strip() if check else None
    commit = subprocess.check_output(['git', 'rev-parse', '--short=8', 'HEAD'], cwd=WORK, text=True).strip()
    sample['expected_commit'] = commit
    sample['commit_ok'] = bool(check and commit in check.stdout)
    sample['semantic_ok'] = bool(check and ('semantic-replay-check' in check.stdout) == (case == 'semantic'))
    help_check = subprocess.run([str(artifact), '--help'], capture_output=True) if sample['artifact_ok'] else None
    sample['help_ok'] = bool(help_check and help_check.returncode == 0)
    if help_check:
        (out / 'artifact.help').write_bytes(help_check.stdout)
    sample['disk_free_before'] = free_before
    sample['disk_free_min_after'] = free(WORK.parent)
    sample['work_bytes'] = du(WORK)
    sample['cache_bytes'] = du(CACHE[tool]) if tool in CACHE else 0
    sample['total_bytes'] = du(WORK, *(CACHE[tool],) if tool in CACHE else ())
    if tool in ['struo', 'baseline']:
        sample['actions'], sample['actions_not_hit'] = struo_actions()
        logs = out / 'struo-logs'
        logs.mkdir()
        for path in (STATE / 'logs/struo/logs').glob('*.log'):
            with path.open('rb') as source, gzip.open(logs / (path.name + '.gz'), 'wb') as destination:
                shutil.copyfileobj(source, destination)
    if tool == 'mbx':
        text = (out / 'build.log').read_text(errors='replace')
        sample['mbx_summary'] = [l for l in text.splitlines() if l.startswith('mbx')][-12:]
    return sample


def record(sample):
    with (HERE / 'samples.jsonl').open('a') as f:
        f.write(json.dumps(sample) + '\n')
    print(json.dumps({k: sample[k] for k in sample if k != 'mbx_summary'}), flush=True)
    assert sample['exit'] == 0 and all(sample[key] for key in ['artifact_ok', 'commit_ok', 'semantic_ok', 'help_ok']), sample


def seed(tool):
    out = HERE / 'raw' / f'seed-{tool}'
    out.mkdir(parents=True, exist_ok=False)
    fresh(CASES['no-change'])
    sample = build(tool, 'seed', 'no-change', 0, out)
    snap = SEEDS / (tool + '.tar.zst')
    assert not snap.exists(), snap
    SEEDS.mkdir(parents=True, exist_ok=True)
    start = time.monotonic()
    subprocess.check_call(['tar', '--use-compress-program=zstd -q -T2 -3',
                           '-cf', str(snap), '-C', str(CACHE[tool]), '.'])
    sample['archive_zstd3_bytes'] = snap.stat().st_size
    sample['archive_seconds'] = round(time.monotonic() - start, 3)
    sample['snapshot_bytes'] = du(CACHE[tool])
    record(sample)


def observe(tool, case, round_):
    out = HERE / 'raw' / f'r{round_}-{tool}-{case}'
    out.mkdir(parents=True, exist_ok=False)
    fresh(CASES[case])
    restore = 0.0
    if tool in CACHE:
        assert not CACHE[tool].exists()
        CACHE[tool].mkdir(parents=True)
        start = time.monotonic()
        subprocess.check_call(['tar', '--use-compress-program=zstd', '-xf',
                               str(SEEDS / (tool + '.tar.zst')), '-C', str(CACHE[tool])])
        restore = time.monotonic() - start
    sample = build(tool, 'consumer' if tool in CACHE else 'no-cache', case, round_, out)
    sample['restore_seconds'] = round(restore, 3)
    record(sample)


def round_(n):
    tools = ['mbx', 'baseline', 'struo'] if n % 2 else ['struo', 'baseline', 'mbx']
    observe('cargo', 'no-change', n)
    for case in ['no-change', 'commit-term', 'commit-core']:
        for tool in tools:
            observe(tool, case, n)


if __name__ == '__main__':
    (STATE / 'config').mkdir(parents=True, exist_ok=True)
    if sys.argv[1] == 'seed':
        seed(sys.argv[2])
    elif sys.argv[1] == 'round':
        round_(int(sys.argv[2]))
    elif sys.argv[1] == 'observe':
        observe(sys.argv[2], sys.argv[3], int(sys.argv[4]))
