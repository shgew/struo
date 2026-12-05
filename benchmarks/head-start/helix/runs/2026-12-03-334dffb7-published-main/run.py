#!/usr/bin/env python3
"""Retained Helix measurement driver. Run through mise after building Struo."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import time

REPO = Path(__file__).resolve().parents[5]
OUT = Path(__file__).resolve().parent
STATE = Path('/home/user/helix-benchmark-state')
WORK = STATE / 'work'
PIN = '334dffb7966b7e74c48cf7041e802863c282f997'
HELIX = '1a3fdfda6dfdda4567af6093a6249bb2bb422fc6'
BINARY = STATE / 'struo'
ENV = dict(os.environ)
for key in list(ENV):
    if key.startswith(('CARGO_PROFILE_', 'CARGO_BUILD_', 'CARGO_TARGET_', 'STRUO_')):
        ENV.pop(key)
for key in ['CARGO_INCREMENTAL', 'RUSTFLAGS', 'RUSTDOCFLAGS', 'CARGO_ENCODED_RUSTFLAGS',
            'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'LD_PRELOAD']:
    ENV.pop(key, None)
ENV.update(CARGO_HOME=str(STATE / 'cargo'), XDG_CONFIG_HOME=str(STATE / 'config'),
           XDG_CACHE_HOME=str(STATE / 'cache'), XDG_STATE_HOME=str(STATE / 'logs'),
           STRUO_CACHE_PROVIDER='local', STRUO_CACHE_MAX_SIZE='0',
           RUSTUP_TOOLCHAIN='1.100.1', HELIX_DISABLE_AUTO_GRAMMAR_BUILD='1')
NATIVE = ['taskset', '-c', '0-7', 'cargo', 'build', '--locked', '--quiet',
          '-p', 'helix-term', '--bin', 'hx', '-j', '8']
STRUO = ['taskset', '-c', '0-7', str(BINARY), '--cpu-limit', '8', '--memory-limit',
         '6GiB', 'build', 'cargo_helix_term_bin_hx', '--quiet']
SAMPLES = []


def execute(argv, cwd=WORK):
    return subprocess.check_output(argv, cwd=cwd, env=ENV, stderr=subprocess.STDOUT)


def save_json(path, value):
    path.write_text(json.dumps(value, indent=2) + '\n')


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as f:
        for block in iter(lambda: f.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


def artifact(tool):
    return WORK / ('target/debug/hx' if tool == 'cargo' else '.struo/out/cargo_helix_term_bin_hx/hx')


def measure(scenario, round_, tool, order):
    free = shutil.disk_usage(STATE).free
    assert free > 800 * 1024**2, f'Disk safety stop: {free} bytes free'
    stem = OUT / 'raw' / f'{scenario}-{round_}-{tool}'
    assert not stem.with_suffix('.json').exists(), stem
    argv = list(NATIVE if tool == 'cargo' else STRUO)
    if tool == 'cargo' and scenario != 'clean':
        argv.append('--offline')
    with stem.with_suffix('.stdout').open('wb') as stdout, stem.with_suffix('.stderr').open('wb') as stderr:
        started = time.time()
        before = time.perf_counter()
        proc = subprocess.run(argv, cwd=WORK, env=ENV, stdout=stdout, stderr=stderr)
        elapsed = time.perf_counter() - before
    row = dict(scenario=scenario, round=round_, tool=tool, order=order, seconds=elapsed,
               status=proc.returncode, started=started, argv=argv, cwd=str(WORK))
    save_json(stem.with_suffix('.json'), row)
    SAMPLES.append(row)
    with (OUT / 'samples.jsonl').open('a') as f:
        f.write(json.dumps(row) + '\n')
    print(f'{scenario} {round_} {tool}: {elapsed:.6f}s status={proc.returncode}', flush=True)
    assert proc.returncode == 0, stem.with_suffix('.stderr')
    checks = {}
    for flag in ['--version', '--help']:
        data = execute([str(artifact(tool)), flag])
        (OUT / 'raw' / f'{scenario}-{round_}-{tool}.{flag[2:]}').write_bytes(data)
        checks[flag] = data.decode()
    return checks


def pair(scenario, round_, clean=False):
    order = ['cargo', 'struo'] if round_ % 2 else ['struo', 'cargo']
    outputs = []
    for index, tool in enumerate(order):
        if clean:
            paths = [WORK / 'target', STATE / 'cargo'] if tool == 'cargo' else [WORK / '.struo', STATE / 'cache']
            for path in paths:
                if path.exists():
                    shutil.rmtree(path)
        outputs.append(measure(scenario, round_, tool, index + 1))
    assert outputs[0] == outputs[1], (scenario, round_, outputs)
    return outputs[0]


def summarize():
    groups = {}
    for row in SAMPLES:
        groups.setdefault(row['scenario'], {}).setdefault(row['tool'], []).append(row['seconds'])
    result = {}
    for scenario, tools in groups.items():
        cells = {}
        for tool, values in tools.items():
            cells[tool] = dict(n=len(values), median=statistics.median(values), minimum=min(values), maximum=max(values))
            if len(values) >= 20:
                cells[tool]['exploratory_nearest_rank_p95'] = sorted(values)[int(len(values) * .95 + .999999) - 1]
        if 'struo' in cells and 'cargo' in cells:
            cells['ratio_of_medians'] = cells['struo']['median'] / cells['cargo']['median']
            cells['median_paired_ratio'] = statistics.median(s / c for s, c in zip(tools['struo'], tools['cargo']))
        result[scenario] = cells
    save_json(OUT / 'summary.json', result)


def main():
    assert execute(['git', 'rev-parse', 'HEAD'], REPO).decode().strip() == PIN
    assert not WORK.exists(), 'Refusing to overwrite benchmark state'
    assert not (OUT / 'samples.jsonl').exists()
    (OUT / 'raw').mkdir()
    shutil.copy2(REPO / 'target/release/struo', BINARY)
    prepared = REPO / '.amp/in/helix-current/prepared'
    execute(['git', 'clone', '--quiet', '--no-hardlinks', str(prepared), str(WORK)], REPO)
    assert execute(['git', 'rev-parse', 'HEAD']).decode().strip() == HELIX
    execute(['git', 'apply', str(OUT / 'setup.patch')])
    execute(['git', 'add', '-u'])
    (WORK / 'struo.toml').write_text('[local_execution_state]\nenabled = true\nmax_size = "2GiB"\n')
    shutil.copy2(WORK / 'struo.toml', OUT / 'struo.toml')
    save_json(OUT / 'meta.json', dict(struo_revision=PIN, helix_revision=HELIX,
        binary_sha256=digest(BINARY), lock_sha256=digest(WORK / 'Cargo.lock'),
        environment_overrides={k: ENV[k] for k in ['CARGO_HOME', 'XDG_CONFIG_HOME', 'XDG_CACHE_HOME',
            'XDG_STATE_HOME', 'STRUO_CACHE_PROVIDER', 'STRUO_CACHE_MAX_SIZE', 'RUSTUP_TOOLCHAIN',
            'HELIX_DISABLE_AUTO_GRAMMAR_BUILD']},
        build_command='mise exec -- cargo build --locked --release -p struo-cli --bin struo -j 8',
        source_dirty_patch=execute(['git', 'diff', 'HEAD', '--binary'], REPO).decode(),
        host=execute(['uname', '-a'], REPO).decode(), cpu=execute(['lscpu'], REPO).decode(),
        memory=execute(['free', '-b'], REPO).decode(), rustc=execute(['rustc', '-Vv'], REPO).decode(),
        cargo=execute(['cargo', '-Vv'], REPO).decode(),
        scope='hx only, default features, dev debug=0, no automatic grammars, eight CPUs, 6GiB Struo scheduling budget'))
    leaf = WORK / 'helix-term/src/commands.rs'
    core = WORK / 'helix-core/src/lib.rs'
    main_rs = WORK / 'helix-term/src/main.rs'
    originals = {p: p.read_bytes() for p in [leaf, core, main_rs]}
    try:
        for round_ in range(1, 4):
            pair('clean', round_, clean=True)
        for round_ in range(1, 21):
            pair('unchanged', round_)
        for name, path in [('leaf', leaf), ('core', core)]:
            for round_ in range(1, 21):
                with path.open('ab') as f:
                    f.write(f'\n// published-main-334dffb7-{name}-novel-{round_}\n'.encode())
                (OUT / 'raw' / f'{name}-{round_}.patch').write_bytes(execute(['git', 'diff', 'HEAD', '--binary']))
                pair(name, round_)
            path.write_bytes(originals[path])
            pair(f'{name}-revert', 1)
        original = originals[main_rs].decode()
        before = 'println!("helix {}", VERSION_AND_GIT_HASH);'
        assert original.count(before) == 1
        for round_ in range(1, 6):
            prefix = f'helix-probe-334dffb7-{round_}'
            main_rs.write_text(original.replace(before, f'println!("{prefix} {{}}", VERSION_AND_GIT_HASH);'))
            changed = pair('semantic-change', round_)
            assert changed['--version'].startswith(prefix + ' ')
            main_rs.write_bytes(originals[main_rs])
            reverted = pair('semantic-revert', round_)
            assert reverted['--version'].startswith('helix ')
        save_json(OUT / 'validation.json', dict(paired_version_help=True, novel_semantic_versions=5,
            semantic_reverts=5, dependency_option_removed_source_controls=False,
            full_editor_behavior=False, binaries={tool: digest(artifact(tool)) for tool in ['cargo', 'struo']}))
    finally:
        for path, original in originals.items():
            path.write_bytes(original)
        summarize()


if __name__ == '__main__':
    main()
