// Run actions on a Remote Execution API service from a browser, over gRPC-web.
import { StruoError } from "./error.mjs";
import { GRPC_WEB_HEADERS, all, decode, encode, first, frame, unframe } from "./protobuf.mjs";
import {
  SERVICE, decodeActionResult, decodeDigest, decodeStatus, digestOf, encodeAction,
  encodeCommand, encodeDigest, encodeDirectory, statusError, validDigest,
} from "./reapi.mjs";

const NOT_FOUND = 5;
const CACHE_POLICIES = new Set(["readWrite", "writeOnly", "off"]);
// gRPC-web has no client streaming, so ByteStream uploads are out of reach
// and every blob travels in a batch call. Servers accept at least 4 MiB.
const BATCH_BYTES = 3 * 1024 * 1024;

/**
 * Runs actions on one Remote Execution API instance reached over gRPC-web,
 * such as Buildbarn or BuildBuddy behind a gRPC-web proxy, or an executor
 * served from a Web Worker.
 */
export class Compute {
  #url;
  #instanceName;
  #headers;
  #fetch;
  #inline = new Map();

  constructor({ url, instanceName = "", headers = {}, fetch = globalThis.fetch.bind(globalThis) } = {}) {
    if (typeof url !== "string" || url.length === 0) throw new TypeError("url must be the gRPC-web endpoint");
    if (typeof fetch !== "function") throw new TypeError("fetch must be a function");
    this.#url = url.replace(/\/+$/, "");
    this.#instanceName = instanceName;
    this.#headers = headers;
    this.#fetch = fetch;
  }

  /** Store bytes on the service and return their digest. */
  async putBlob(bytes, { signal } = {}) {
    const blob = toBytes(bytes);
    const digest = await digestOf(blob);
    await this.#upload(new Map([[digest.hash, blob]]), signal);
    return digest;
  }

  /** Read a blob, such as an output or captured stream, by digest. */
  async getBlob(digest, { signal } = {}) {
    if (!validDigest(digest)) throw new TypeError("digest must be { hash, sizeBytes }");
    const inline = this.#inline.get(digest.hash);
    if (inline) return inline;
    if (digest.sizeBytes === 0) return new Uint8Array();
    const [response] = await this.#call("ContentAddressableStorage", "BatchReadBlobs", encode([
      [1, this.#instanceName],
      [2, encodeDigest(digest)],
    ]), signal);
    const entry = decode(first(decode(response), 1) ?? new Uint8Array());
    const status = decodeStatus(first(entry, 3));
    if (status.code !== 0) throw statusError(status, `Reading blob ${digest.hash}`);
    return first(entry, 2) ?? new Uint8Array();
  }

  /**
   * Run `action`, or return its cached result.
   *
   * `inputs` maps paths relative to the input root to bytes, strings, or
   * digests from `putBlob`. Outputs come back as digests by path.
   */
  async run(action, { signal } = {}) {
    signal?.throwIfAborted();
    const request = validAction(action);
    const blobs = new Map();
    const store = async (bytes) => {
      const digest = await digestOf(bytes);
      blobs.set(digest.hash, bytes);
      return digest;
    };
    const inputRootDigest = await store(await this.#inputRoot(request.inputs, store));
    const commandDigest = await store(encodeCommand(request));
    const actionBytes = encodeAction({
      commandDigest,
      inputRootDigest,
      timeoutMs: request.timeoutMs,
      doNotCache: request.cachePolicy === "off",
      platform: request.platform,
    });
    const actionDigest = await store(actionBytes);
    await this.#upload(blobs, signal);

    if (request.cachePolicy === "readWrite") {
      const cached = await this.#cachedResult(actionDigest, signal);
      if (cached) return { actionDigest, cached: true, result: cached };
    }
    const messages = await this.#call("Execution", "Execute", encode([
      [1, this.#instanceName],
      [3, request.cachePolicy !== "readWrite"],
      [6, encodeDigest(actionDigest)],
    ]), signal);
    const operation = messages.map(decode).findLast((message) => first(message, 3) === 1);
    if (!operation) throw new StruoError("Execution ended before the operation finished");
    if (first(operation, 4)) throw statusError(decodeStatus(first(operation, 4)), "Execution");
    const response = decode(first(decode(first(operation, 5) ?? new Uint8Array()), 2) ?? new Uint8Array());
    const status = decodeStatus(first(response, 3));
    if (status.code !== 0) throw statusError(status, "Execution");
    return {
      actionDigest,
      cached: first(response, 2) === 1,
      result: await this.#keepInline(decodeActionResult(first(response, 1) ?? new Uint8Array())),
    };
  }

  async #inputRoot(inputs, store) {
    const root = { files: new Map(), directories: new Map() };
    for (const [path, content] of Object.entries(inputs)) {
      const parts = path.split("/");
      if (parts.some((part) => part === "" || part === "." || part === "..")) {
        throw new TypeError(`input path ${JSON.stringify(path)} must be relative and normalized`);
      }
      let dir = root;
      for (const part of parts.slice(0, -1)) {
        if (!dir.directories.has(part)) dir.directories.set(part, { files: new Map(), directories: new Map() });
        dir = dir.directories.get(part);
      }
      const digest = validDigest(content) ? content : await store(toBytes(content));
      dir.files.set(parts.at(-1), digest);
    }
    const serialize = async (dir) => encodeDirectory({
      files: [...dir.files].map(([name, digest]) => ({ name, digest })),
      directories: await Promise.all([...dir.directories].map(async ([name, child]) => ({
        name, digest: await store(await serialize(child)),
      }))),
    });
    return serialize(root);
  }

  async #upload(blobs, signal) {
    if (blobs.size === 0) return;
    const digests = await Promise.all([...blobs.values()].map(digestOf));
    const [response] = await this.#call("ContentAddressableStorage", "FindMissingBlobs", encode([
      [1, this.#instanceName],
      ...digests.map((digest) => [2, encodeDigest(digest)]),
    ]), signal);
    const missing = all(decode(response ?? new Uint8Array()), 2).map(decodeDigest);
    let batch = [];
    let size = 0;
    const flush = async () => {
      if (batch.length === 0) return;
      const [reply] = await this.#call("ContentAddressableStorage", "BatchUpdateBlobs", encode([
        [1, this.#instanceName],
        ...batch.map((digest) => [2, encode([[1, encodeDigest(digest)], [2, blobs.get(digest.hash)]])]),
      ]), signal);
      for (const entry of all(decode(reply ?? new Uint8Array()), 1)) {
        const status = decodeStatus(first(decode(entry), 2));
        if (status.code !== 0) throw statusError(status, "Uploading inputs");
      }
      batch = [];
      size = 0;
    };
    for (const digest of missing) {
      if (!blobs.has(digest.hash)) continue;
      if (digest.sizeBytes > BATCH_BYTES) {
        throw new StruoError(`Blob ${digest.hash} is ${digest.sizeBytes} bytes; gRPC-web uploads take at most ${BATCH_BYTES}`);
      }
      if (size + digest.sizeBytes > BATCH_BYTES) await flush();
      batch.push(digest);
      size += digest.sizeBytes;
    }
    await flush();
  }

  async #cachedResult(actionDigest, signal) {
    try {
      const [response] = await this.#call("ActionCache", "GetActionResult", encode([
        [1, this.#instanceName],
        [2, encodeDigest(actionDigest)],
      ]), signal);
      return this.#keepInline(decodeActionResult(response ?? new Uint8Array()));
    } catch (error) {
      if (error.grpcStatus === NOT_FOUND) return null;
      throw error;
    }
  }

  // Keep streams the server returned inline so getBlob reads them locally.
  async #keepInline({ stdoutRaw, stderrRaw, ...result }) {
    for (const [name, raw] of [["stdout", stdoutRaw], ["stderr", stderrRaw]]) {
      if (raw && !result[name]) {
        result[name] = await digestOf(raw);
        this.#inline.set(result[name].hash, raw);
      }
    }
    return result;
  }

  async #call(service, method, message, signal) {
    const response = await this.#fetch(`${this.#url}/${SERVICE}.${service}/${method}`, {
      method: "POST",
      headers: { ...this.#headers, ...GRPC_WEB_HEADERS },
      body: frame([message]),
      signal,
    });
    signal?.throwIfAborted();
    if (!response.ok) throw new StruoError(`${method} failed with HTTP status ${response.status}`);
    const { messages, trailers } = unframe(new Uint8Array(await response.arrayBuffer()));
    const code = Number(trailers["grpc-status"] ?? response.headers.get("grpc-status") ?? 0);
    if (code !== 0) {
      const message = decodeURIComponent(trailers["grpc-message"] ?? response.headers.get("grpc-message") ?? "");
      const error = statusError({ code, message }, method);
      error.grpcStatus = code;
      throw error;
    }
    return messages;
  }
}

function validAction(action) {
  if (action == null || typeof action !== "object") throw new TypeError("action must be an object");
  const { argv, cachePolicy = "readWrite", timeoutMs } = action;
  if (!Array.isArray(argv) || argv.length === 0 || argv.some((arg) => typeof arg !== "string")) {
    throw new TypeError("action.argv must be a non-empty array of strings");
  }
  if (!CACHE_POLICIES.has(cachePolicy)) throw new TypeError("action.cachePolicy must be readWrite, writeOnly, or off");
  if (timeoutMs != null && !(Number.isSafeInteger(timeoutMs) && timeoutMs > 0)) {
    throw new TypeError("action.timeoutMs must be a positive integer");
  }
  return {
    argv,
    env: action.env ?? {},
    cwd: action.cwd ?? "",
    inputs: action.inputs ?? {},
    outputs: action.outputs ?? [],
    platform: action.platform ?? {},
    timeoutMs,
    cachePolicy,
  };
}

function toBytes(value) {
  if (typeof value === "string") return new TextEncoder().encode(value);
  if (value instanceof Uint8Array) return value;
  if (value instanceof ArrayBuffer) return new Uint8Array(value);
  throw new TypeError("content must be a string, Uint8Array, or ArrayBuffer");
}


export { createExecutor, serveWorker, workerFetch } from "./reapi-executor.mjs";
