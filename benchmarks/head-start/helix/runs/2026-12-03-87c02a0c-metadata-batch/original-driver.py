#!/usr/bin/env python3
"""Default-mode fresh-checkout restores from a fixed filesystem seed."""
import datetime
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import time

ROOT = Path(__file__).resolve().parents[5]
OUT = Path(__file__).resolve().parent
STATE = ROOT / '.amp/in/helix-cache-restore-state'
WORK = STATE / 'work'
OLD = Path('/home/user/helix-benchmark-state')
BINARY = OLD / 'struo-recovered'
PIN = '9cbebd571412f7b9af0484468f806508716caa5c'
HELIX = '1a3fdfda6dfdda4567af6093a6249bb2bb422fc6'
ENV = dict(os.environ)
for key in list(ENV):
    if key.startswith(('CARGO_PROFILE_', 'CARGO_BUILD_', 'CARGO_TARGET_', 'STRUO_')):
        ENV.pop(key)
for key in ['CARGO_INCREMENTAL', 'RUSTFLAGS', 'RUSTDOCFLAGS', 'CARGO_ENCODED_RUSTFLAGS',
            'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'LD_PRELOAD']:
    ENV.pop(key, None)
ENV.update(CARGO_HOME=str(OLD / 'cargo'), XDG_CONFIG_HOME=str(STATE / 'config'),
           XDG_CACHE_HOME=str(STATE / 'local'), XDG_STATE_HOME=str(STATE / 'logs'),
           RUSTUP_TOOLCHAIN='1.100.1', HELIX_DISABLE_AUTO_GRAMMAR_BUILD='1')
NATIVE = ['taskset', '-c', '0-7', 'cargo', 'build', '--locked', '--quiet',
          '-p', 'helix-term', '--bin', 'hx', '-j', '8', '--offline',
          '--target-dir', str(STATE / 'native-target')]
STRUO = ['taskset', '-c', '0-7', str(BINARY), '--cpu-limit', '8',
         '--memory-limit', '6GiB', 'build', 'cargo_helix_term_bin_hx', '--quiet']
SAMPLES = []


def digest(path):
    with path.open('rb') as file:
        return hashlib.file_digest(file, 'sha256').hexdigest()


def save(name, data):
    (OUT / name).write_text(json.dumps(data, indent=2) + '\n')


def execute(argv, cwd=WORK, data=None):
    return subprocess.check_output(argv, cwd=cwd, input=data, env=ENV, stderr=subprocess.STDOUT)


def fresh(scenario, round_):
    for path in [WORK, STATE / 'local', STATE / 'native-target']:
        if path.exists():
            shutil.rmtree(path)
    execute(['git', '-c', 'advice.detachedHead=false', 'clone', '--quiet',
             '--local', str(STATE / 'upstream'), str(WORK)], STATE)
    if scenario in ['leaf', 'core']:
        path = WORK / ('helix-term/src/commands.rs' if scenario == 'leaf' else 'helix-core/src/lib.rs')
        with path.open('a') as file:
            file.write(f'\n// cache-focus novel {scenario} edit {round_}\n')
    elif scenario == 'semantic':
        path = WORK / 'helix-term/src/main.rs'
        text = path.read_text()
        needle = 'println!("helix {}", VERSION_AND_GIT_HASH)'
        assert text.count(needle) == 1
        path.write_text(text.replace(needle, 'println!("helix-cache-probe {}", VERSION_AND_GIT_HASH)'))
    if (STATE / 'seed').exists():
        shutil.rmtree(STATE / 'store')
        execute(['cp', '-al', str(STATE / 'seed'), str(STATE / 'store')], STATE)
    assert not (WORK / '.struo').exists()
    assert not (STATE / 'local').exists()
    assert not (STATE / 'native-target').exists()


def measure(scenario, round_, tool):
    assert shutil.disk_usage(STATE).free > 700 * 1024**2
    stem = OUT / 'raw' / f'{scenario}-{round_}-{tool}'
    argv = NATIVE if tool == 'cargo' else STRUO
    with stem.with_suffix('.stdout').open('wb') as stdout, stem.with_suffix('.stderr').open('wb') as stderr:
        started = time.time()
        before = time.perf_counter()
        proc = subprocess.run(argv, cwd=WORK, env=ENV, stdout=stdout, stderr=stderr)
        elapsed = time.perf_counter() - before
    sample = dict(scenario=scenario, round=round_, tool=tool, seconds=elapsed,
                  status=proc.returncode, started=started, argv=argv)
    SAMPLES.append(sample)
    with (OUT / 'samples.jsonl').open('a') as file:
        file.write(json.dumps(sample) + '\n')
    print(f'{scenario} {round_} {tool}: {elapsed:.6f}s status={proc.returncode}', flush=True)
    if tool == 'struo':
        matches = []
        for path in (STATE / 'logs/struo/logs').glob('*.log'):
            with path.open() as file:
                row = next((r for r in map(json.loads, file) if r['fields'].get('message') == 'session started'), None)
            if row and row['fields'].get('command') == 'build':
                stamp = datetime.datetime.fromisoformat(row['timestamp'].replace('Z', '+00:00')).timestamp()
                if started <= stamp <= started + elapsed:
                    matches.append(path)
        assert len(matches) == 1, matches
        stem.with_suffix('.log.gz').write_bytes(gzip.compress(matches[0].read_bytes()))
    assert proc.returncode == 0, stem
    artifact = STATE / 'native-target/debug/hx' if tool == 'cargo' else WORK / '.struo/out/cargo_helix_term_bin_hx/hx'
    outputs = []
    for flag in ['version', 'help']:
        data = execute([str(artifact), '--' + flag])
        stem.with_suffix('.' + flag).write_bytes(data)
        outputs.append(data)
    sample['artifact_sha256'] = digest(artifact)
    save('artifact-checks.json', SAMPLES)
    return outputs


def main():
    assert not STATE.exists() and not (OUT / 'samples.jsonl').exists()
    assert digest(BINARY) == '7af6d732fb85470ee3c2b79f8c31d3895e25107a45be6fa21a3184f06ae73105'
    assert execute(['git', 'rev-parse', 'origin/main'], ROOT).decode().strip() == PIN
    assert not execute(['git', 'diff', '87c02a0c', PIN, '--', 'Cargo.toml', 'Cargo.lock', 'crates'], ROOT)
    STATE.mkdir(parents=True)
    (OUT / 'raw').mkdir()
    (STATE / 'config/struo').mkdir(parents=True)
    (STATE / 'store').mkdir()
    (STATE / 'config/struo/config.toml').write_text(
        f'[infrastructures.benchmark]\nkind = "object_store"\nurl = "file://{STATE}/store"\n\n'
        '[infrastructure.cache]\nprovider = "benchmark"\n')
    shutil.copy2(STATE / 'config/struo/config.toml', OUT / 'provider.toml')
    execute(['git', 'clone', '--quiet', '--no-hardlinks', str(OLD / 'work'), str(STATE / 'upstream')], STATE)
    assert execute(['git', 'rev-parse', 'HEAD'], STATE / 'upstream').decode().strip() == HELIX
    patch = gzip.decompress((OUT.parent / '2026-12-03-283af68e-recovery/setup.patch.gz').read_bytes())
    (OUT / 'setup.patch').write_bytes(patch)
    execute(['git', 'apply', '-'], STATE / 'upstream', patch)
    (STATE / 'upstream/struo.toml').write_text('[local_execution_state]\nenabled = false\n')
    execute(['git', 'add', '.'], STATE / 'upstream')
    execute(['git', '-c', 'user.name=benchmark', '-c', 'user.email=benchmark@struo.run',
             '-c', 'commit.gpgsign=false', 'commit', '--quiet', '-m', 'benchmark setup'], STATE / 'upstream')
    save('meta.json', dict(published_revision=PIN, binary_sha256=digest(BINARY),
        binary_origin='Retained release build on283af68e plus recovery patch; published87c02a0c, runtime/manifests unchanged through9cbebd57',
        helix_revision=HELIX, fixture_revision=execute(['git', 'rev-parse', 'HEAD'], STATE / 'upstream').decode().strip(),
        lock_sha256=digest(STATE / 'upstream/Cargo.lock'), rustc=execute(['rustc', '-Vv'], STATE).decode(),
        cargo=execute(['cargo', '-Vv'], STATE).decode(), host=execute(['uname', '-a'], STATE).decode(),
        cpu=execute(['lscpu'], STATE).decode(), environment_overrides={k:ENV[k] for k in ['CARGO_HOME','XDG_CONFIG_HOME','XDG_CACHE_HOME','XDG_STATE_HOME','RUSTUP_TOOLCHAIN','HELIX_DISABLE_AUTO_GRAMMAR_BUILD']},
        compiler_state='Cargo native incremental default preserved. Struo default stateless shared-cache mode, local_execution_state disabled. No preexisting compiler state for either tool.',
        method='Five interleaved pairs per fresh scenario; alternating tool order; each tool receives newly cloned checkout and no local build/cache/compiler state. Same file-store seed reset before each observation.',
        cache='Same-orb local filesystem object store, not cloud or network. Pristine seed snapshotted with hardlinks; seed objects read-only, verified by full SHA256 manifests before and after. OS cache not flushed.',
        excluded='Checkout/setup, toolchain/source build, existing Cargo dependency acquisition, additional dependency prefetch, seeding, seed reset, output checks. Struo timed source/output restoration included.'))
    fresh('fresh', 0)
    before = time.perf_counter()
    (OUT / 'prefetch.log').write_bytes(execute(['cargo', 'fetch', '--locked', '--target', 'x86_64-unknown-linux-gnu']))
    save('preparation.json', dict(additional_prefetch_seconds=time.perf_counter()-before,
                                 original_dependency_acquisition='Not remeasured; reused pinned Cargo source store'))
    measure('seed', 0, 'struo')
    execute(['cp', '-al', str(STATE / 'store'), str(STATE / 'seed')], STATE)
    manifest = {}
    for file in sorted((STATE / 'seed').rglob('*')):
        if file.is_file():
            file.chmod(0o444)
            manifest[str(file.relative_to(STATE / 'seed'))] = dict(bytes=file.stat().st_size, sha256=digest(file))
    save('seed-manifest.json', manifest)
    try:
        for round_ in range(1, 6):
            for scenario in ['fresh', 'leaf', 'core']:
                outputs = []
                for tool in (['cargo', 'struo'] if round_ % 2 else ['struo', 'cargo']):
                    fresh(scenario, round_)
                    outputs.append(measure(scenario, round_, tool))
                assert outputs[0] == outputs[1]
        for scenario in ['semantic', 'revert']:
            outputs = []
            for tool in ['cargo', 'struo']:
                fresh(scenario, 1)
                outputs.append(measure(scenario, 1, tool))
            assert outputs[0] == outputs[1]
            assert outputs[0][0].startswith(b'helix-cache-probe ' if scenario == 'semantic' else b'helix ')
        assert manifest == {str(f.relative_to(STATE / 'seed')): dict(bytes=f.stat().st_size,sha256=digest(f))
                            for f in sorted((STATE / 'seed').rglob('*')) if f.is_file()}
        save('validation.json', dict(paired_outputs_match=True, semantic_change_and_revert=True, seed_unchanged=True))
    finally:
        summary = {}
        for scenario in ['seed', 'fresh', 'leaf', 'core', 'semantic', 'revert']:
            for tool in ['cargo', 'struo']:
                values = [s['seconds'] for s in SAMPLES if s['scenario']==scenario and s['tool']==tool and s['status']==0]
                if values:
                    summary.setdefault(scenario,{})[tool] = dict(n=len(values),median=statistics.median(values),minimum=min(values),maximum=max(values))
        save('summary.json', {'restored': summary})


if __name__ == '__main__':
    main()
