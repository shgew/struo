// A Remote Execution API executor that runs in the browser: it answers the
// gRPC-web calls Compute makes, keeps blobs and results in memory, and runs
// commands written as JavaScript functions. Serve it from a Web Worker with
// serveWorker and reach it from a page with workerFetch.
import { StruoError } from "./error.mjs";
import { all, decode, encode, first, frame, text, unframe } from "./protobuf.mjs";
import {
  SERVICE, decodeAction, decodeCommand, decodeDigest, decodeDirectory, digestOf,
  encodeActionResult, encodeDigest, encodeStatus, encodeTree,
} from "./reapi.mjs";

const OK = 0;
const INVALID_ARGUMENT = 3;
const DEADLINE_EXCEEDED = 4;
const NOT_FOUND = 5;
const FAILED_PRECONDITION = 9;
const RESOURCE_EXHAUSTED = 8;
const UNIMPLEMENTED = 12;
const PROTOCOL = "struo.grpc-web.v1";

class GrpcError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

/**
 * `commands` maps a program name, `argv[0]`, to a function that receives
 * `{ argv, env, cwd, files, signal }`, where `files` maps input paths to
 * bytes, and returns `{ exitCode, stdout, stderr, files }`. A declared
 * output that names a directory collects the files produced under it.
 * `maxBatchBytes` is the largest batch call the executor accepts.
 */
export function createExecutor({ commands, maxBatchBytes = 4 * 1024 * 1024 }) {
  if (commands == null || typeof commands !== "object" ||
      Object.values(commands).some((command) => typeof command !== "function")) {
    throw new TypeError("commands must map program names to functions");
  }
  const cas = new Map();
  const actionCache = new Map();
  const stats = { executions: 0, cacheHits: 0 };

  const blob = (digest) => {
    if (digest.sizeBytes === 0) return new Uint8Array();
    const bytes = cas.get(digest.hash);
    if (!bytes) throw new GrpcError(FAILED_PRECONDITION, `missing blob ${digest.hash}`);
    return bytes;
  };
  const put = async (bytes) => {
    const digest = await digestOf(bytes);
    cas.set(digest.hash, bytes);
    return digest;
  };

  async function inputFiles(rootDigest) {
    const files = new Map();
    const walk = (digest, prefix) => {
      const dir = decodeDirectory(blob(digest));
      for (const file of dir.files) files.set(prefix + file.name, blob(file.digest));
      for (const child of dir.directories) walk(child.digest, `${prefix}${child.name}/`);
    };
    walk(rootDigest, "");
    return files;
  }

  async function execute(request, signal) {
    const fields = decode(request);
    const actionDigest = decodeDigest(first(fields, 6));
    const skipCache = first(fields, 3) === 1;
    if (!skipCache && actionCache.has(actionDigest.hash)) {
      stats.cacheHits++;
      return { result: actionCache.get(actionDigest.hash), cached: true };
    }
    const action = decodeAction(blob(actionDigest));
    const command = decodeCommand(blob(action.commandDigest));
    const files = await inputFiles(action.inputRootDigest);
    const run = commands[command.argv[0]];
    stats.executions++;
    let produced;
    if (!run) {
      produced = { exitCode: 127, stderr: `${command.argv[0]}: command not found\n` };
    } else {
      const controller = new AbortController();
      const abort = () => controller.abort();
      signal?.addEventListener("abort", abort, { once: true });
      const deadline = action.timeoutMs
        ? setTimeout(() => controller.abort(new GrpcError(DEADLINE_EXCEEDED, "action timed out")), action.timeoutMs)
        : null;
      try {
        produced = await Promise.race([
          Promise.resolve(run({ argv: command.argv, env: command.env, cwd: command.cwd, files, signal: controller.signal })),
          new Promise((_, reject) => controller.signal.addEventListener("abort", () => reject(controller.signal.reason), { once: true })),
        ]);
      } finally {
        clearTimeout(deadline);
        signal?.removeEventListener("abort", abort);
      }
    }
    const bytes = (value) => (typeof value === "string" ? new TextEncoder().encode(value) : value);
    const outputs = {};
    const outputDirectories = {};
    const producedFiles = Object.entries(produced.files ?? {});
    for (const path of command.outputs) {
      const full = command.cwd ? `${command.cwd}/${path}` : path;
      const content = produced.files?.[full];
      if (content != null) {
        outputs[path] = await put(bytes(content));
        continue;
      }
      const inside = new Map();
      for (const [file, value] of producedFiles) {
        if (file.startsWith(`${full}/`)) inside.set(file.slice(full.length + 1), await put(bytes(value)));
      }
      if (inside.size > 0) outputDirectories[path] = await put(await encodeTree(inside));
    }
    const result = encodeActionResult({
      exitCode: produced.exitCode ?? 0,
      stdout: produced.stdout != null ? await put(bytes(produced.stdout)) : null,
      stderr: produced.stderr != null ? await put(bytes(produced.stderr)) : null,
      outputs,
      outputDirectories,
    });
    if ((produced.exitCode ?? 0) === 0 && !action.doNotCache) actionCache.set(actionDigest.hash, result);
    return { result, cached: false };
  }

  const withinBatch = (bytes) => {
    if (bytes > maxBatchBytes) {
      throw new GrpcError(RESOURCE_EXHAUSTED, `batch of ${bytes} bytes exceeds ${maxBatchBytes}`);
    }
  };

  const methods = {
    "build.bazel.remote.execution.v2.Capabilities/GetCapabilities": async () => encode([
      [1, encode([[1, 1], [4, maxBatchBytes]])],
      [2, encode([[1, 1], [2, true]])],
    ]),
    "google.bytestream.ByteStream/Write": async (_request, _signal, messages) => {
      const parts = messages.map(decode);
      const name = text(first(parts[0], 1));
      const match = name.match(/(?:^|\/)uploads\/[^/]+\/blobs\/([0-9a-f]{64})\/(\d+)$/);
      if (!match) throw new GrpcError(INVALID_ARGUMENT, `bad resource name ${name}`);
      const joined = new Uint8Array(Number(match[2]));
      let offset = 0;
      for (const part of parts) {
        if ((first(part, 2) ?? 0) !== offset) throw new GrpcError(INVALID_ARGUMENT, "write offsets are not contiguous");
        const data = first(part, 10) ?? new Uint8Array();
        if (offset + data.length > joined.length) throw new GrpcError(INVALID_ARGUMENT, "write exceeds the blob size");
        joined.set(data, offset);
        offset += data.length;
      }
      const actual = await digestOf(joined);
      if (offset !== joined.length || actual.hash !== match[1]) {
        throw new GrpcError(INVALID_ARGUMENT, "written content does not match the digest");
      }
      cas.set(actual.hash, joined);
      return encode([[1, offset]]);
    },
    "google.bytestream.ByteStream/Read": async (request) => {
      const name = text(first(decode(request), 1));
      const match = name.match(/(?:^|\/)blobs\/([0-9a-f]{64})\/(\d+)$/);
      if (!match) throw new GrpcError(INVALID_ARGUMENT, `bad resource name ${name}`);
      const data = cas.get(match[1]);
      if (!data) throw new GrpcError(NOT_FOUND, "blob not found");
      return encode([[10, data]]);
    },
    "build.bazel.remote.execution.v2.ContentAddressableStorage/FindMissingBlobs": async (request) => encode(
      all(decode(request), 2).map(decodeDigest)
        .filter((digest) => digest.sizeBytes > 0 && !cas.has(digest.hash))
        .map((digest) => [2, encodeDigest(digest)]),
    ),
    "build.bazel.remote.execution.v2.ContentAddressableStorage/BatchUpdateBlobs": async (request) => {
      withinBatch(request.length);
      const responses = [];
      for (const entry of all(decode(request), 2)) {
        const fields = decode(entry);
        const digest = decodeDigest(first(fields, 1));
        const data = first(fields, 2) ?? new Uint8Array();
        const actual = await digestOf(data);
        const valid = actual.hash === digest.hash && actual.sizeBytes === digest.sizeBytes;
        if (valid) cas.set(digest.hash, data.slice());
        responses.push([1, encode([
          [1, encodeDigest(digest)],
          [2, encodeStatus(valid ? { code: OK } : { code: INVALID_ARGUMENT, message: "digest does not match content" })],
        ])]);
      }
      return encode(responses);
    },
    "build.bazel.remote.execution.v2.ContentAddressableStorage/BatchReadBlobs": async (request) => {
      const digests = all(decode(request), 2).map(decodeDigest);
      withinBatch(digests.reduce((sum, digest) => sum + digest.sizeBytes, 0));
      return encode(digests.map((digest) => {
        const data = digest.sizeBytes === 0 ? new Uint8Array() : cas.get(digest.hash);
        return [1, encode([
          [1, encodeDigest(digest)],
          [2, data],
          [3, data ? null : encodeStatus({ code: NOT_FOUND, message: "blob not found" })],
        ])];
      }));
    },
    "build.bazel.remote.execution.v2.ActionCache/GetActionResult": async (request) => {
      const digest = decodeDigest(first(decode(request), 2));
      const result = actionCache.get(digest.hash);
      if (!result) throw new GrpcError(NOT_FOUND, "no cached result");
      stats.cacheHits++;
      return result;
    },
    "build.bazel.remote.execution.v2.Execution/Execute": async (request, signal) => {
      let response;
      try {
        const { result, cached } = await execute(request, signal);
        response = encode([[1, result], [2, cached]]);
      } catch (error) {
        if (!(error instanceof GrpcError)) throw error;
        response = encode([[3, encodeStatus({ code: error.code, message: error.message })]]);
      }
      return encode([
        [1, `operations/${crypto.randomUUID()}`],
        [3, true],
        [5, encode([[1, `type.googleapis.com/${SERVICE}.ExecuteResponse`], [2, response]])],
      ]);
    },
  };

  return {
    stats,
    /** Answer one gRPC-web request, the way a server behind fetch would. */
    async fetch(url, { body, signal } = {}) {
      const path = new URL(url, "http://executor.invalid").pathname;
      const match = path.match(/\/([\w.]+\/\w+)$/);
      const method = match && methods[match[1]];
      const reply = (messages, code = OK, message = "") => new Response(
        frame(messages, { "grpc-status": String(code), ...(message ? { "grpc-message": encodeURIComponent(message) } : {}) }),
        { status: 200, headers: { "content-type": "application/grpc-web+proto" } },
      );
      if (!method) return reply([], UNIMPLEMENTED, `${path} is not served`);
      try {
        const { messages } = unframe(new Uint8Array(await new Response(body).arrayBuffer()));
        return reply([await method(messages[0] ?? new Uint8Array(), signal, messages)]);
      } catch (error) {
        if (error instanceof GrpcError) return reply([], error.code, error.message);
        return reply([], INVALID_ARGUMENT, error.message);
      }
    },
  };
}

/** Answer gRPC-web requests that workerFetch posts to this worker. */
export function serveWorker(executor, scope = globalThis) {
  const controllers = new Map();
  scope.addEventListener("message", async ({ data }) => {
    if (data?.protocol !== PROTOCOL) return;
    if (data.type === "abort") {
      controllers.get(data.id)?.abort();
      return;
    }
    if (data.type !== "fetch") return;
    const controller = new AbortController();
    controllers.set(data.id, controller);
    try {
      const response = await executor.fetch(data.url, { body: data.body, signal: controller.signal });
      const body = new Uint8Array(await response.arrayBuffer());
      scope.postMessage({
        protocol: PROTOCOL, type: "response", id: data.id,
        status: response.status, headers: [...response.headers], body,
      }, [body.buffer]);
    } catch (error) {
      scope.postMessage({ protocol: PROTOCOL, type: "error", id: data.id, message: String(error?.message ?? error) });
    } finally {
      controllers.delete(data.id);
    }
  });
}

/** A fetch function that sends each request to a worker running serveWorker. */
export function workerFetch(worker) {
  const pending = new Map();
  worker.addEventListener("message", ({ data }) => {
    if (data?.protocol !== PROTOCOL) return;
    const request = pending.get(data.id);
    if (!request) return;
    pending.delete(data.id);
    if (data.type === "response") {
      request.resolve(new Response(data.body, { status: data.status, headers: data.headers }));
    } else {
      request.reject(new StruoError(data.message));
    }
  });
  return async (url, { body, signal } = {}) => {
    signal?.throwIfAborted();
    const bytes = new Uint8Array(await new Response(body).arrayBuffer());
    const id = crypto.randomUUID();
    return new Promise((resolve, reject) => {
      const abort = () => {
        pending.delete(id);
        worker.postMessage({ protocol: PROTOCOL, type: "abort", id });
        reject(signal.reason);
      };
      signal?.addEventListener("abort", abort, { once: true });
      const settle = (done) => (value) => {
        signal?.removeEventListener("abort", abort);
        done(value);
      };
      pending.set(id, { resolve: settle(resolve), reject: settle(reject) });
      worker.postMessage({ protocol: PROTOCOL, type: "fetch", id, url: String(url), body: bytes }, [bytes.buffer]);
    });
  };
}
