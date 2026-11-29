import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync, execFileSync } from 'node:child_process';
import { stats, summarize, sha256 } from './warm-edit-summary.mjs';

const root = path.dirname(fileURLToPath(import.meta.url));
const sample = (tool, round, seconds) => ({ scenario: 'first-edit-0', tool, round, seconds, exit_code: 0, signal: null });
function temp(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'warm-edit-test-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}
test('median, exploratory p95 threshold and smoke disclaimer', () => {
  assert.equal(stats([3, 1, 2]).median, 2);
  assert.equal(stats([1, 2, 3, 4]).median, 2.5);
  assert.equal(stats([1, 2, 3]).p95, null);
  assert.match(stats([1, 2, 3]).interpretation, /insufficient/);
  assert.equal(stats(Array.from({ length: 20 }, (_, i) => i + 1)).p95, 19);
  for (const xs of [[], [NaN], [Infinity], [-1], [0]]) assert.throws(() => stats(xs));
});
test('ratios pair by round rather than divide medians; invalid evidence fails', () => {
  const samples = [sample('native', 1, 1), sample('native', 2, 100), sample('patched', 2, 50), sample('patched', 1, 2)];
  const cell = summarize(samples, 2, ['native', 'patched'])[0];
  assert.equal(cell.paired_ratios['patched/native'].median, 1.25);
  assert.match(cell.paired_ratios['patched/native'].uncertainty, /No inferential interval/);
  assert.throws(() => summarize(samples.slice(1), 2, ['native', 'patched']), /Incomplete/);
  assert.throws(() => summarize([...samples, samples[0]], 2, ['native', 'patched']), /Duplicate/);
  assert.throws(() => summarize([{ ...samples[0], exit_code: 7 }], 1, ['native', 'patched']), /Failed/);
  assert.throws(() => summarize([{ ...samples[0], round: 3 }], 2, ['native', 'patched']), /round/);
});
test('shell syntax and streaming file hash', async t => {
  execFileSync('bash', ['-n', path.join(root, 'warm-edit.sh')]);
  const dir = temp(t);
  const file = path.join(dir, 'hash');
  fs.writeFileSync(file, 'abc');
  assert.equal(await sha256(file), 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
});
test('measurement wrapper propagates errors and retains timing and logs', t => {
  const dir = temp(t);
  const entry = path.join(dir, 'summary.mjs');
  fs.symlinkSync(path.join(root, 'warm-edit-summary.mjs'), entry);
  for (const [scenario, command, args] of [['failed', 'sh', ['-c', 'echo evidence >&2; exit 7']], ['missing', '/not/a/command', []]]) {
    fs.mkdirSync(path.join(dir, 'raw', `${scenario}--patched--1`), { recursive: true });
    const run = spawnSync('node', [entry, 'measure', dir, dir, 'patched', scenario, '1', command, ...args], { encoding: 'utf8' });
    assert.notEqual(run.status, 0);
    const timing = JSON.parse(fs.readFileSync(path.join(dir, 'raw', `${scenario}--patched--1`, 'time.json')));
    assert.ok(timing.seconds > 0);
    assert.notEqual(timing.exit_code, 0);
    if (scenario === 'failed') assert.match(fs.readFileSync(path.join(dir, 'raw', `${scenario}--patched--1`, 'stderr'), 'utf8'), /evidence/);
    else assert.match(timing.error, /ENOENT/);
  }
});
test('fake-tool driver: independent snapshots, stable root, paired edits, hooks, provenance and collision refusal', t => {
  const dir = temp(t);
  const harness = path.join(dir, 'harness');
  const prepared = path.join(dir, 'prepared');
  const bins = path.join(dir, 'bin');
  fs.mkdirSync(path.join(harness, 'toy'), { recursive: true });
  fs.mkdirSync(prepared);
  fs.mkdirSync(bins);
  for (const file of ['warm-edit.sh', 'warm-edit-summary.mjs']) fs.copyFileSync(path.join(root, file), path.join(harness, file));
  const git = (cwd, ...args) => execFileSync('git', ['-C', cwd, ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
  for (const cwd of [harness, prepared]) {
    git(cwd, 'init', '-q');
    git(cwd, 'config', 'user.name', 'Test');
    git(cwd, 'config', 'user.email', 'test@example.invalid');
    git(cwd, 'config', 'commit.gpgsign', 'false');
  }
  fs.writeFileSync(path.join(prepared, 'leaf.rs'), 'leaf\n');
  fs.writeFileSync(path.join(prepared, 'core.rs'), 'core\n');
  fs.writeFileSync(path.join(prepared, '.gitignore'), 'artifact\ncompiler-state\n');
  git(prepared, 'add', '.');
  git(prepared, 'commit', '-qm', 'fixture');
  const revision = git(prepared, 'rev-parse', 'HEAD');
  fs.appendFileSync(path.join(prepared, 'core.rs'), '// prepared setup\n');
  const fake = path.join(bins, 'fake');
  fs.writeFileSync(fake, `#!/usr/bin/env node
const fs = require('fs');
if (process.argv.includes('--version')) { console.log('fake 1'); process.exit(0); }
const cwd = process.argv.includes('-C') ? process.argv[process.argv.indexOf('-C')+1] : process.cwd();
process.chdir(cwd);
if (process.env.CARGO_INCREMENTAL) throw new Error('native isolation missing');
const tool = process.argv.includes('-C') ? require('path').basename(process.argv[1]) : 'native';
const cache = process.env.XDG_CACHE_HOME + '/owner';
if (fs.existsSync(cache) && fs.readFileSync(cache, 'utf8') !== tool) throw new Error('cross-tool cache');
fs.writeFileSync(cache, tool);
fs.writeFileSync('artifact', fs.readFileSync('leaf.rs'));
fs.writeFileSync('compiler-state', 'warm');
fs.appendFileSync(process.env.WARM_EDIT_RESULTS + '/observations.jsonl', JSON.stringify({tool, cwd, inode:fs.statSync('.').ino, leaf:fs.readFileSync('leaf.rs','utf8'), config:fs.existsSync('struo.toml') ? fs.readFileSync('struo.toml','utf8') : ''})+'\\n');
`);
  fs.chmodSync(fake, 0o755);
  fs.writeFileSync(path.join(bins, 'rustc'), '#!/bin/sh\necho fake-rustc\n', { mode: 0o755 });
  fs.writeFileSync(path.join(harness, 'toy', 'project.sh'), `revision=${revision}
root_target=toy
edits='leaf.rs core.rs'
native_fetch=true
native_version='echo fake-native'
native_build='${fake}'
setup_notes='prepared fixture'
isolate_env() { unset CARGO_INCREMENTAL; }
warm_edit_apply() { cp leaf.rs leaf.backup; printf '// behavioral edit\\n' >>leaf.rs; }
warm_edit_revert() { mv leaf.backup leaf.rs; }
warm_edit_assert() { if [[ $2 == changed ]]; then grep -q behavioral artifact; else ! grep -q behavioral artifact; fi; }
warm_edit_drop_state() { rm compiler-state; }
`);
  git(harness, 'add', '.');
  git(harness, 'commit', '-qm', 'harness');
  const results = path.join(dir, 'results');
  const env = { ...process.env, PATH: `${bins}:${process.env.PATH}`, STRUO_BINARY: fake, BASELINE_STRUO_BINARY: fake, RUNS: '2', PROFILES: '', CARGO_INCREMENTAL: '0' };
  const run = spawnSync('bash', [path.join(harness, 'warm-edit.sh'), 'toy', prepared, results], { env, encoding: 'utf8' });
  assert.equal(run.status, 0, `${run.stdout}\n${run.stderr}`);
  assert.equal(fs.readFileSync(path.join(prepared, 'core.rs'), 'utf8'), 'core\n// prepared setup\n');
  assert.equal(fs.readFileSync(path.join(prepared, 'leaf.rs'), 'utf8'), 'leaf\n');
  const observations = fs.readFileSync(path.join(results, 'observations.jsonl'), 'utf8').trim().split('\n').map(JSON.parse);
  assert.equal(new Set(observations.map(x => x.cwd)).size, 1);
  assert.equal(new Set(observations.map(x => x.inode)).size, 1);
  assert.ok(observations.filter(x => x.tool === 'patched').every(x => x.config.includes('max_size = "2GiB"')));
  assert.ok(observations.filter(x => x.tool !== 'patched').every(x => !x.config.includes('local_execution_state')));
  const summary = JSON.parse(fs.readFileSync(path.join(results, 'summary.json')));
  assert.equal(summary.meta.runs, 2);
  assert.equal(summary.cells.length, 9);
  assert.ok(summary.cells.every(c => c.tools.native.n === 2 && c.tools.patched.p95 === null));
  assert.match(fs.readFileSync(path.join(results, 'RESULTS.md'), 'utf8'), /SMOKE RUN/);
  const first = summary.samples.filter(x => x.scenario === 'no-op' && x.round === 1).map(x => x.tool);
  const second = summary.samples.filter(x => x.scenario === 'no-op' && x.round === 2).map(x => x.tool);
  assert.deepEqual(first, ['native', 'patched', 'baseline']);
  assert.deepEqual(second, [...first].reverse());
  const sequence = fs.readFileSync(path.join(results, 'raw', 'sequence-edit-0--native--2.patch'), 'utf8');
  assert.match(sequence, /paired warm edit 1/);
  assert.match(sequence, /paired warm edit 2/);
  assert.match(fs.readFileSync(path.join(results, 'fixtures.txt'), 'utf8'), /behavioral_fixture=true/);
  assert.equal(summary.meta.binaries.patched.sha256.length, 64);
  const collision = spawnSync('bash', [path.join(harness, 'warm-edit.sh'), 'toy', prepared, results], { env, encoding: 'utf8' });
  assert.notEqual(collision.status, 0);
  assert.match(collision.stderr, /refusing to overwrite/);
  const config = path.join(harness, 'toy', 'project.sh');
  const withoutHooks = fs.readFileSync(config, 'utf8').split('\n').filter(line => !line.startsWith('warm_edit_')).join('\n');
  fs.writeFileSync(config, withoutHooks);
  const minimalResults = path.join(dir, 'minimal-results');
  const minimalEnv = { ...env, RUNS: '1', BASELINE_STRUO_BINARY: '' };
  const minimal = spawnSync('bash', [path.join(harness, 'warm-edit.sh'), 'toy', prepared, minimalResults], { env: minimalEnv, encoding: 'utf8' });
  assert.equal(minimal.status, 0, minimal.stderr);
  assert.match(fs.readFileSync(path.join(minimalResults, 'fixtures.txt'), 'utf8'), /behavioral_fixture=false\noutput_only_local_fixture=false/);
  assert.equal(JSON.parse(fs.readFileSync(path.join(minimalResults, 'summary.json'))).cells.length, 5);
  fs.appendFileSync(config, "\nnative_build='echo wrapper-failure >&2; exit 7'\n");
  const failureResults = path.join(dir, 'failed-results');
  const failed = spawnSync('bash', [path.join(harness, 'warm-edit.sh'), 'toy', prepared, failureResults], { env: minimalEnv, encoding: 'utf8' });
  assert.notEqual(failed.status, 0);
  const failedRaw = path.join(failureResults, 'raw', 'seed--native--0');
  assert.equal(JSON.parse(fs.readFileSync(path.join(failedRaw, 'time.json'))).exit_code, 7);
  assert.match(fs.readFileSync(path.join(failedRaw, 'stderr'), 'utf8'), /wrapper-failure/);
  assert.equal(fs.existsSync(path.join(failureResults, 'RESULTS.md')), false);
});
