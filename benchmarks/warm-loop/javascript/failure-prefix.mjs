import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { performance } from 'node:perf_hooks'
import { fileURLToPath } from 'node:url'

const [baseline, candidate, count = '20'] = process.argv.slice(2)
const rounds = Number(count)
assert(baseline && candidate && Number.isInteger(rounds) && rounds > 0,
  'usage: node failure-prefix.mjs BASELINE_COMMIT CANDIDATE_COMMIT [PAIRS] > samples.jsonl')
assert.equal(process.version, 'v26.10.0')
const npm = execFileSync('npm', ['--version'], { encoding: 'utf8' }).trim()
assert.equal(npm, '11.19.1')
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'struo-js-failures-'))
const fixture = path.dirname(fileURLToPath(import.meta.url))
const sha = bytes => createHash('sha256').update(bytes).digest('hex')
const modes = ['before', 'after', 'native']
const setups = {}
const sample = row => process.stdout.write(JSON.stringify(row) + '\n')
const fromGit = (rev, file) => execFileSync('git', ['show', `${rev}:crates/struo-frontend/prelude/${file}.star`], { encoding: 'utf8' })
const fragment = (source, start) => {
  const [, body] = source.split(`def ${start}():\n`)
  return body.split("'''")[1]
}

function prepare(mode, rev) {
  const root = path.join(scratch, mode)
  fs.mkdirSync(root)
  fs.mkdirSync(path.join(root, 'home'))
  const env = { PATH: process.env.PATH, HOME: path.join(root, 'home'), CI: '1', LANG: 'C.UTF-8' }
  for (const file of ['package.json', 'package-lock.json']) fs.copyFileSync(path.join(fixture, file), path.join(root, file))
  const result = spawnSync('npm', ['ci', '--ignore-scripts', '--no-audit', '--no-fund'], { cwd: root, env, encoding: 'utf8' })
  assert.ifError(result.error)
  assert.equal(result.status, 0, result.stderr)
  const adapter = path.join(root, 'adapter.mjs')
  if (rev) {
    const source = fragment(fromGit(rev, 'javascript_coverage'), '_javascript_coverage_adapter') +
      fragment(fromGit(rev, 'javascript'), '_javascript_test_adapter')
    fs.writeFileSync(adapter, source)
    sample({ setup: mode, revision: rev, adapterSha256: sha(source) })
  }
  setups[mode] = { root, env, adapter }
}

function run(mode, runner, size, round) {
  const { root, env, adapter } = setups[mode]
  const entry = runner === 'jest' ? 'node_modules/jest/bin/jest.js' : 'node_modules/vitest/vitest.mjs'
  const runnerArgs = runner === 'vitest' ? ['--globals', '--maxWorkers=1'] : []
  const stdout = fs.openSync(path.join(root, 'stdout'), 'w')
  const stderr = fs.openSync(path.join(root, 'stderr'), 'w')
  const nativePath = path.join(root, 'report.json')
  fs.rmSync(nativePath, { force: true })
  const normalizedPath = path.join(root, 'normalized.json')
  fs.rmSync(normalizedPath, { force: true })
  const args = mode === 'native'
    ? runner === 'jest'
      ? [entry, '--no-cache', '--runInBand', '--json', '--outputFile=report.json', '--runTestsByPath', 'case.test.cjs']
      : [entry, 'run', ...runnerArgs, '--no-cache', '--reporter=json', '--outputFile=report.json', 'case.test.cjs']
    : [adapter, '--struo-runner-type', runner === 'synthetic' ? 'vitest' : runner,
      '--struo-runner', runner === 'synthetic' ? 'fake.cjs' : entry, '--struo-runner-via-node', 'true',
      '--struo-target', 'fixture', '--struo-source', 'case.test.cjs', '--struo-native-results', 'report.json',
      '--struo-results', 'normalized.json', '--', ...runnerArgs]
  const start = performance.now()
  const execution = spawnSync(process.execPath, args, { cwd: root, env, stdio: ['ignore', stdout, stderr] })
  const ms = performance.now() - start
  fs.closeSync(stdout)
  fs.closeSync(stderr)
  assert.ifError(execution.error)
  assert.equal(execution.status, 1, fs.readFileSync(path.join(root, 'stderr'), 'utf8').slice(0, 2000))
  const native = fs.readFileSync(nativePath)
  const [result] = JSON.parse(native).testResults.flatMap(suite => suite.assertionResults)
  assert.equal(result.status, 'failed')
  const expected = Array.from(result.failureMessages.join('\n').replace(/\x1b\[[0-9;]*m/g, '')).slice(0, 4000).join('')
  assert(expected.includes('🙂'))
  let normalizedSha256
  if (mode !== 'native') {
    const normalized = fs.readFileSync(normalizedPath)
    const report = JSON.parse(normalized)
    assert.equal(report.status, 'failed')
    assert.deepEqual(report.summary, { total: 1, passed: 0, failed: 1, skipped: 0, flaky: 0 })
    assert.equal(report.cases[0].attempts[0].failure.message, expected)
    normalizedSha256 = sha(normalized)
  }
  sample({ mode, runner, round, size, ms, exit: execution.status, nativeBytes: native.length, nativeSha256: sha(native),
    normalizedSha256, prefixSha256: sha(expected), stdoutBytes: fs.statSync(path.join(root, 'stdout')).size,
    stderrBytes: fs.statSync(path.join(root, 'stderr')).size })
  return [sha(native), normalizedSha256, sha(expected)]
}

try {
  sample({ node: process.version, npm, rounds, lockfileSha256: sha(fs.readFileSync(path.join(fixture, 'package-lock.json'))),
    arch: os.arch(), platform: os.platform(), release: os.release(), cpu: os.cpus()[0].model })
  prepare('before', baseline)
  prepare('after', candidate)
  prepare('native')
  for (const size of [16, 500000]) {
    for (const mode of modes.slice(0, 2)) {
      const { root } = setups[mode]
      const assertionResults = [{ title: 'failure', status: 'failed', failureMessages: ['\x1b[31mstart\x1b[39m', '🙂x'.repeat(size)] }]
      fs.writeFileSync(path.join(root, 'synthetic.json'), JSON.stringify({ testResults: [{ name: 'case.test.cjs', assertionResults }] }))
      fs.writeFileSync(path.join(root, 'fake.cjs'), "require('node:fs').copyFileSync('synthetic.json', 'report.json'); process.exit(1)\n")
    }
    for (let round = 0; round < rounds; round++) {
      const order = round % 2 ? ['after', 'before'] : ['before', 'after']
      assert.deepEqual(...order.map(mode => run(mode, 'synthetic', size, round)))
    }
  }
  for (const { root } of Object.values(setups)) {
    fs.writeFileSync(path.join(root, 'case.test.cjs'), "test('failure', () => { throw new Error('🙂x'.repeat(16384)) })\n")
  }
  for (let round = 0; round < rounds; round++) {
    for (const runner of round % 2 ? ['vitest', 'jest'] : ['jest', 'vitest']) {
      const offset = round % modes.length
      const order = [...modes.slice(offset), ...modes.slice(0, offset)]
      const hashes = (Math.floor(round / modes.length) % 2 ? order.reverse() : order).map(mode => run(mode, runner, 16384, round)[2])
      assert.equal(new Set(hashes).size, 1)
    }
  }
} finally {
  fs.rmSync(scratch, { recursive: true, force: true })
}
