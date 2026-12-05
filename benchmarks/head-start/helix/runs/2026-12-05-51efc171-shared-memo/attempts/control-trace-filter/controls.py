#!/usr/bin/env python3
"""Untimed fresh-checkout compatibility controls against clean Cargo outputs."""
import hashlib
import json
import shutil
import subprocess
from pathlib import Path

import run

ROOT = Path('/home/user/memo-correctness-state')
MANIFEST = '''[package]
name = "memo-probe"
version = "0.1.0"
edition = "2021"
[workspace]
members = ["leaf"]
[dependencies]
leaf = { path = "leaf" }
[profile.dev]
debug = 0
'''
MAIN = 'fn main() { println!("{}:{}", leaf::message(), if cfg!(debug_assertions) { "checks" } else { "no-checks" }); }\n'
REUSE = {'reused a stored analysis', 'reused remembered deferred graph'}


def fixture(work, case):
    run.remove(work)
    (work / 'src').mkdir(parents=True)
    (work / 'leaf/src').mkdir(parents=True)
    manifest = MANIFEST + ('debug-assertions = false\n' if case == 'compiler-option' else '')
    (work / 'Cargo.toml').write_text(manifest)
    (work / 'src/main.rs').write_text(MAIN)
    (work / 'leaf/Cargo.toml').write_text('[package]\nname="leaf"\nversion="0.1.0"\nedition="2021"\n')
    value = 'beta' if case == 'dependency' else 'alpha'
    (work / 'leaf/src/lib.rs').write_text(f'pub fn message() -> &\'static str {{ "{value}" }}\n')
    subprocess.run(['cargo', 'generate-lockfile', '--offline'], cwd=work, env=run.ENV,
                   check=True, capture_output=True)
    if case == 'removed-source':
        (work / 'leaf/src/lib.rs').unlink()


def check(tool, case, installed):
    work = ROOT / ('relocated' if case == 'relocated' else 'work')
    fixture(work, case)
    out = run.HERE / 'validation' / f'{tool}-{case}'
    out.mkdir(parents=True, exist_ok=False)
    env = dict(run.ENV, XDG_CACHE_HOME=str(ROOT / 'cache'),
               XDG_STATE_HOME=str(ROOT / 'logs' / f'{tool}-{case}'),
               STRUO_CACHE_PROVIDER='local')
    binary = installed if case == 'reinstalled' else run.STRUO
    if tool == 'cargo':
        argv = ['cargo', 'build', '--offline', '--locked', '--bin', 'memo-probe']
    else:
        argv = [str(binary), '-vvv', '-C', str(work), 'build', 'cargo_memo_probe_bin_memo_probe']
        analysis = ROOT / 'cache/struo/cas/analysis'
        if case == 'corrupt-records':
            records = list(analysis.rglob('*.json'))
            assert records, 'no records to corrupt'
            for record in records:
                record.write_bytes(b'not JSON')
        if case == 'unavailable-memos':
            run.remove(analysis)
            analysis.write_text('not a directory')
    completed = subprocess.run(argv, cwd=work, env=env, capture_output=True)
    (out / 'stdout').write_bytes(completed.stdout)
    (out / 'stderr').write_bytes(completed.stderr)
    messages = []
    logs = Path(env['XDG_STATE_HOME']) / 'struo/logs'
    if logs.exists():
        shutil.copytree(logs, out / 'logs')
        for path in logs.glob('*.log'):
            messages.extend(json.loads(line).get('fields', {}).get('message')
                            for line in path.open())
    reused = sum(message in REUSE for message in messages)
    sample = dict(tool=tool, case=case, argv=argv, exit=completed.returncode,
                  memo_reuse_events=reused)
    if case == 'removed-source':
        sample['ok'] = completed.returncode != 0
    else:
        artifact = work / ('target/debug/memo-probe' if tool == 'cargo' else
                           '.struo/out/cargo_memo_probe_bin_memo_probe/memo-probe')
        output = subprocess.run([str(artifact)], capture_output=True, text=True) if artifact.is_file() else None
        expected = {'dependency': 'beta:checks', 'compiler-option': 'alpha:no-checks'}.get(case, 'alpha:checks')
        sample.update(actual=output.stdout.strip() if output else None, expected=expected)
        sample['ok'] = bool(completed.returncode == 0 and output and output.returncode == 0 and sample['actual'] == expected)
        if tool == 'struo' and case == 'reinstalled':
            sample['ok'] &= reused > 0
        if tool == 'struo' and case == 'relocated':
            sample['ok'] &= reused == 0
    with (run.HERE / 'controls.jsonl').open('a') as destination:
        destination.write(json.dumps(sample) + '\n')
    print(json.dumps(sample), flush=True)
    assert sample['ok'], sample


if __name__ == '__main__':
    assert not ROOT.exists(), ROOT
    ROOT.mkdir()
    installed = ROOT / 'reinstalled-struo'
    shutil.copy2(run.STRUO, installed)
    assert hashlib.file_digest(installed.open('rb'), 'sha256').hexdigest() == json.loads(
        (run.HERE / 'pins.json').read_text())['struo']
    try:
        for tool in ['cargo', 'struo']:
            for case in ['seed', 'reinstalled', 'dependency', 'compiler-option',
                         'removed-source', 'relocated', 'corrupt-records', 'unavailable-memos']:
                check(tool, case, installed)
    finally:
        run.remove(ROOT)
