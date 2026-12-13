import assert from "node:assert/strict";
import { test } from "node:test";
import { Compute } from "./lib/compute.mjs";
import { createExecutor } from "./lib/reapi-executor.mjs";
import { StruoError } from "./lib/error.mjs";

const decoder = new TextDecoder();

function fixture() {
  const executor = createExecutor({
    commands: {
      upper: ({ files, argv }) => ({
        files: { [argv[2]]: decoder.decode(files.get(argv[1])).toUpperCase() },
        stdout: `read ${files.size} files\n`,
      }),
      fail: () => ({ exitCode: -2, stderr: "broken\n" }),
      hang: ({ signal }) => new Promise((_, reject) => signal.addEventListener("abort", () => reject(signal.reason))),
    },
  });
  const compute = new Compute({ url: "https://executor.test/", fetch: executor.fetch });
  return { executor, compute };
}

const upper = (text, extra = {}) => ({
  argv: ["upper", "src/in.txt", "out/result.txt"],
  inputs: { "src/in.txt": text, "src/nested/other.txt": "x" },
  outputs: ["out/result.txt"],
  ...extra,
});

test("runs an action over gRPC-web, then answers from the action cache", async () => {
  const { executor, compute } = fixture();
  const first = await compute.run(upper("hello"));
  const second = await compute.run(upper("hello"));
  const changed = await compute.run(upper("other"));

  assert.equal(first.result.exitCode, 0);
  assert.equal(first.cached, false);
  assert.equal(decoder.decode(await compute.getBlob(first.result.outputs["out/result.txt"])), "HELLO");
  assert.equal(decoder.decode(await compute.getBlob(first.result.stdout)), "read 2 files\n");
  assert.equal(second.cached, true);
  assert.deepEqual(second.actionDigest, first.actionDigest);
  assert.equal(changed.cached, false);
  assert.equal(decoder.decode(await compute.getBlob(changed.result.outputs["out/result.txt"])), "OTHER");
  assert.equal(executor.stats.executions, 2);
});

test("cache policies, failures and stored inputs", async () => {
  const { executor, compute } = fixture();
  const stored = await compute.putBlob("from a digest");
  const off = await compute.run(upper(stored, { cachePolicy: "off" }));
  const after = await compute.run(upper(stored));
  const writeOnly = await compute.run(upper(stored, { cachePolicy: "writeOnly" }));
  assert.equal(decoder.decode(await compute.getBlob(off.result.outputs["out/result.txt"])), "FROM A DIGEST");
  assert.equal(after.cached, false, "an uncached run stored its result");
  assert.equal(writeOnly.cached, false, "writeOnly read the cache");
  assert.equal(executor.stats.executions, 3);

  const failed = await compute.run({ argv: ["fail"] });
  assert.equal(failed.result.exitCode, -2);
  assert.equal(decoder.decode(await compute.getBlob(failed.result.stderr)), "broken\n");
  assert.equal((await compute.run({ argv: ["fail"] })).cached, false, "a failure was cached");
  const missing = await compute.run({ argv: ["gcc"] });
  assert.equal(missing.result.exitCode, 127);
});

test("timeouts and cancellation", async () => {
  const { compute } = fixture();
  await assert.rejects(compute.run({ argv: ["hang"], timeoutMs: 50 }), (error) =>
    error instanceof StruoError && /status 4/.test(error.message));
  const controller = new AbortController();
  const run = compute.run({ argv: ["hang"] }, { signal: controller.signal });
  setTimeout(() => controller.abort(new Error("stopped")), 20);
  await assert.rejects(run, /stopped/);
  await assert.rejects(compute.run({ argv: [] }), TypeError);
  await assert.rejects(compute.run(upper("x", { inputs: { "../escape": "x" } })), TypeError);
});

test("reports gRPC errors from an unknown service", async () => {
  const { compute } = fixture();
  const other = new Compute({ url: "https://executor.test/", fetch: async () =>
    new Response(new Uint8Array(), { headers: { "grpc-status": "16", "grpc-message": "token%20expired" } }) });
  await assert.rejects(other.run({ argv: ["upper"] }), /status 16: token expired/);
  assert.ok(compute);
});

test("large blobs go up and come back over ByteStream", async () => {
  const executor = createExecutor({
    maxBatchBytes: 200_000,
    commands: {
      split: ({ files }) => {
        const input = files.get("big.bin");
        return {
          files: {
            "out/copy.bin": input,
            "out/parts/head.bin": input.subarray(0, 10),
            "out/parts/deep/tail.bin": input.subarray(-10),
          },
        };
      },
    },
  });
  const compute = new Compute({ url: "https://executor.test", fetch: executor.fetch });
  const big = new Uint8Array(500_000).map((_, index) => (index * 7) % 251);

  const run = await compute.run({ argv: ["split"], inputs: { "big.bin": big }, outputs: ["out"] });

  assert.equal(run.result.exitCode, 0);
  assert.deepEqual(Object.keys(run.result.outputs).sort(), ["out/copy.bin", "out/parts/deep/tail.bin", "out/parts/head.bin"]);
  assert.deepEqual(run.result.outputDirectories, ["out"]);
  assert.deepEqual(await compute.getBlob(run.result.outputs["out/copy.bin"]), big);
  assert.deepEqual(await compute.getBlob(run.result.outputs["out/parts/deep/tail.bin"]), big.subarray(-10));
  const cached = await compute.run({ argv: ["split"], inputs: { "big.bin": big }, outputs: ["out"] });
  assert.equal(cached.cached, true);
  assert.deepEqual(Object.keys(cached.result.outputs).sort(), Object.keys(run.result.outputs).sort());
});
