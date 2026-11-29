import assert from 'node:assert/strict'
import { spawnSync, execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { performance } from 'node:perf_hooks'
import { fileURLToPath } from 'node:url'

const [before, after, count = '20'] = process.argv.slice(2)
const rounds = Number(count)
assert(before && after && Number.isInteger(rounds) && rounds > 0,
  'usage: node inventory.mjs BASELINE_COMMIT CANDIDATE_COMMIT [PAIRS]')
assert.equal(process.version, 'v26.10.0')
const npm = execFileSync('npm', ['--version'], { encoding: 'utf8' }).trim()
assert.equal(npm, '11.19.1')
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'struo-js-inventory-'))
const fixture = path.dirname(fileURLToPath(import.meta.url))
const hash = bytes => createHash('sha256').update(bytes).digest('hex')
const row = value => process.stdout.write(JSON.stringify(value) + '\n')

function fragment(rev, module, name) {
  const source = execFileSync('git', ['show', `${rev}:crates/struo-frontend/prelude/${module}.star`], { encoding: 'utf8' })
  return source.split(`def ${name}():\n`)[1].split("'''")[1]
}

function prepare(mode, rev) {
  const cwd = path.join(root, mode)
  const home = path.join(cwd, 'home')
  fs.mkdirSync(home, { recursive: true })
  const env = { PATH: process.env.PATH, HOME: home, LANG: 'C.UTF-8', CI: '1' }
  for (const file of ['package.json', 'package-lock.json']) fs.copyFileSync(path.join(fixture, file), path.join(cwd, file))
  const result = spawnSync('npm', ['ci', '--ignore-scripts', '--no-audit', '--no-fund'], { cwd, env, encoding: 'utf8' })
  assert.ifError(result.error)
  assert.equal(result.status, 0, result.stderr)
  if (rev) {
    const source = fragment(rev, 'javascript_coverage', '_javascript_coverage_adapter') +
      fragment(rev, 'javascript', '_javascript_test_adapter')
    fs.writeFileSync(path.join(cwd, 'adapter.mjs'), source)
    row({ mode, revision: rev, adapterSha256: hash(source) })
  }
  return { cwd, env }
}

try {
  row({ node: process.version, npm, rounds, platform: os.platform(), arch: os.arch(), release: os.release(),
    cpu: os.cpus()[0].model, lockfileSha256: hash(fs.readFileSync(path.join(fixture, 'package-lock.json'))) })
  const setup = { before: prepare('before', before), after: prepare('after', after), native: prepare('native') }
  for (const [runner, size] of [['synthetic', 50000], ['jest', 4000], ['vitest', 4000]]) {
    const file = 'inventory.test.cjs'
    const names = Array.from({ length: size }, (_, index) => `case ${size - index}`)
    const status = runner === 'vitest' ? 'skipped' : 'pending'
    const expectedCases = names.map(title => [title, status])
    const expectedInventory = { schema: 'struo.test_inventory.v1', target: 'fixture',
      units: names.map(title => `fixture::${encodeURIComponent(JSON.stringify([file, title]))}`).sort() }
    const entry = { synthetic: 'fake.cjs', jest: 'node_modules/jest/bin/jest.js', vitest: 'node_modules/vitest/vitest.mjs' }[runner]
    const extra = runner === 'vitest' ? ['--globals', '--maxWorkers=1'] : []
    const modes = runner === 'synthetic' ? ['before', 'after'] : ['before', 'after', 'native']
    for (const mode of modes) {
      const { cwd } = setup[mode]
      if (runner === 'synthetic') {
        fs.writeFileSync(path.join(cwd, 'fixture.json'), JSON.stringify({ success: true, testResults: [{ name: file,
          assertionResults: names.map(title => ({ title, fullName: title, status })) }] }))
        fs.writeFileSync(path.join(cwd, entry), "require('node:fs').copyFileSync('fixture.json', 'native.json')\n")
      } else {
        fs.writeFileSync(path.join(cwd, file), `for (let i = ${size}; i > 0; i--) test('case ' + i, () => { throw new Error('inventory must not execute tests') })\n`)
      }
    }
    for (let round = 0; round < rounds; round++) {
      const offset = round % modes.length
      const rotated = [...modes.slice(offset), ...modes.slice(0, offset)]
      const order = modes.length > 2 && Math.floor(round / modes.length) % 2 ? rotated.reverse() : rotated
      const inventories = []
      for (const mode of order) {
        const { cwd, env } = setup[mode]
        for (const output of ['native.json', 'inventory.json']) fs.rmSync(path.join(cwd, output), { force: true })
        const args = mode === 'native'
          ? runner === 'jest'
            ? [entry, '--no-cache', '--runInBand', '--json', '--outputFile=native.json', '--runTestsByPath', file, '--testNamePattern', '(?!)']
            : [entry, 'run', ...extra, '--no-cache', '--reporter=json', '--outputFile=native.json', file, '--testNamePattern', '(?!)']
          : ['adapter.mjs', '--struo-target', 'fixture', '--struo-runner-type', runner === 'synthetic' ? 'vitest' : runner,
            '--struo-runner-via-node', 'true', '--struo-runner', entry, '--struo-inventory', '--struo-results', 'inventory.json',
            '--struo-native-results', 'native.json', '--struo-source', file, '--', ...extra]
        const started = performance.now()
        const result = spawnSync(process.execPath, args, { cwd, env, encoding: 'utf8' })
        const ms = performance.now() - started
        row({ runner, size, mode, round, ms, exit: result.status, stdout: result.stdout, stderr: result.stderr })
        assert.ifError(result.error)
        assert.equal(result.status, 0, result.stderr)
        const native = JSON.parse(fs.readFileSync(path.join(cwd, 'native.json')))
        assert.equal(native.success, true)
        assert.deepEqual(native.testResults.flatMap(suite => suite.assertionResults.map(test => [test.title, test.status])), expectedCases)
        if (mode !== 'native') {
          const inventory = fs.readFileSync(path.join(cwd, 'inventory.json'))
          assert.deepEqual(JSON.parse(inventory), expectedInventory)
          inventories.push(hash(inventory))
        }
      }
      assert.equal(...inventories)
    }
  }
} finally {
  fs.rmSync(root, { recursive: true, force: true })
}
