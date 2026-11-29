import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';

const root = path.dirname(fileURLToPath(import.meta.url));

test('shared-cache runner preserves existing evidence and supports a new results directory', t => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'head-start-run-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const project = path.join(dir, 'toy');
  const bins = path.join(dir, 'bin');
  fs.mkdirSync(project);
  fs.mkdirSync(bins);
  fs.copyFileSync(path.join(root, 'run.sh'), path.join(dir, 'run.sh'));
  fs.writeFileSync(path.join(project, 'project.sh'), 'isolate_env() { :; }\nrepository=fixture\n');
  fs.writeFileSync(path.join(bins, 'struo'), '#!/bin/sh\nexit 0\n', { mode: 0o755 });
  fs.writeFileSync(path.join(bins, 'git'), '#!/bin/sh\nexit 76\n', { mode: 0o755 });
  const results = path.join(project, 'results');
  fs.mkdirSync(results);
  fs.writeFileSync(path.join(results, 'evidence'), 'retain me');
  const env = { ...process.env, PATH: `${bins}:${process.env.PATH}`, STRUO_BINARY: path.join(bins, 'struo'), RESULTS_DIR: '' };
  const run = (overrides, projectName = 'toy') => spawnSync('sh', [path.join(dir, 'run.sh'), projectName], {
    cwd: dir, env: { ...env, ...overrides }, encoding: 'utf8',
  });
  for (const destination of ['', results, path.join(project, '.state', 'nested-results')]) {
    const refused = run({ RESULTS_DIR: destination });
    assert.equal(refused.status, 2, refused.stderr);
    assert.match(refused.stderr, /refusing|outside/);
    assert.equal(fs.readFileSync(path.join(results, 'evidence'), 'utf8'), 'retain me');
  }
  const state = path.join(project, '.state');
  fs.mkdirSync(state);
  const alias = path.join(dir, 'state-alias');
  fs.symlinkSync(state, alias);
  for (const [destination, projectName] of [
    [path.join(state, 'new-results'), './toy'],
    [path.join(alias, 'new-results'), 'toy'],
  ]) {
    const refused = run({ RESULTS_DIR: destination }, projectName);
    assert.equal(refused.status, 2, refused.stderr);
    assert.match(refused.stderr, /outside/);
    assert.ok(fs.statSync(state).isDirectory());
  }
  const link = path.join(dir, 'results-link');
  fs.symlinkSync(path.join(dir, 'absent'), link);
  const refusedLink = run({ RESULTS_DIR: link });
  assert.equal(refusedLink.status, 2, refusedLink.stderr);
  assert.ok(fs.lstatSync(link).isSymbolicLink());
  const fresh = run({ RESULTS_DIR: 'new-results' });
  assert.equal(fresh.status, 76, fresh.stderr);
  assert.ok(fs.statSync(path.join(dir, 'new-results')).isDirectory());
  assert.equal(fs.readFileSync(path.join(results, 'evidence'), 'utf8'), 'retain me');
});
