// Remote Execution API v2 messages, by the field numbers of
// build/bazel/remote/execution/v2/remote_execution.proto.
import { StruoError } from "./error.mjs";
import { all, decode, encode, first, text } from "./protobuf.mjs";

export const SERVICE = "build.bazel.remote.execution.v2";

/** SHA-256, the digest function every Remote Execution API server supports. */
export async function digestOf(bytes) {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return {
    hash: Array.from(hash, (byte) => byte.toString(16).padStart(2, "0")).join(""),
    sizeBytes: bytes.length,
  };
}

export const encodeDigest = ({ hash, sizeBytes }) => encode([[1, hash], [2, sizeBytes]]);

export function decodeDigest(bytes) {
  const fields = decode(bytes ?? new Uint8Array());
  return { hash: text(first(fields, 1)), sizeBytes: first(fields, 2) ?? 0 };
}

export function validDigest(value) {
  return value && typeof value.hash === "string" && /^[0-9a-f]{64}$/.test(value.hash) &&
    Number.isSafeInteger(value.sizeBytes) && value.sizeBytes >= 0;
}

const byName = ([a], [b]) => (a < b ? -1 : a > b ? 1 : 0);
const properties = (record) => Object.entries(record ?? {}).sort(byName)
  .map(([name, value]) => [1, encode([[1, name], [2, String(value)]])]);

export function encodeCommand({ argv, env, outputs, platform, cwd }) {
  return encode([
    ...argv.map((arg) => [1, arg]),
    ...Object.entries(env ?? {}).sort(byName).map(([name, value]) => [2, encode([[1, name], [2, value]])]),
    [5, platform && Object.keys(platform).length ? encode(properties(platform)) : null],
    [6, cwd],
    ...[...new Set(outputs ?? [])].sort().map((path) => [7, path]),
  ]);
}

export function decodeCommand(bytes) {
  const fields = decode(bytes);
  const pairs = (field) => Object.fromEntries(all(fields, field).map((entry) => {
    const pair = decode(entry);
    return [text(first(pair, 1)), text(first(pair, 2))];
  }));
  const platform = first(fields, 5);
  return {
    argv: all(fields, 1).map(text),
    env: pairs(2),
    platform: platform ? Object.fromEntries(all(decode(platform), 1).map((entry) => {
      const pair = decode(entry);
      return [text(first(pair, 1)), text(first(pair, 2))];
    })) : {},
    cwd: text(first(fields, 6)),
    outputs: [...all(fields, 3), ...all(fields, 4), ...all(fields, 7)].map(text),
  };
}

/** A Directory with its file and subdirectory entries, both sorted by name. */
export function encodeDirectory({ files = [], directories = [] }) {
  const sorted = (entries) => [...entries].sort((a, b) => byName([a.name], [b.name]));
  return encode([
    ...sorted(files).map((file) => [1, encode([[1, file.name], [2, encodeDigest(file.digest)], [4, file.executable]])]),
    ...sorted(directories).map((dir) => [2, encode([[1, dir.name], [2, encodeDigest(dir.digest)]])]),
  ]);
}

export function decodeDirectory(bytes) {
  const fields = decode(bytes);
  const node = (entry) => {
    const node = decode(entry);
    return { name: text(first(node, 1)), digest: decodeDigest(first(node, 2)), executable: first(node, 4) === 1 };
  };
  return { files: all(fields, 1).map(node), directories: all(fields, 2).map(node) };
}

export function encodeAction({ commandDigest, inputRootDigest, timeoutMs, doNotCache, platform }) {
  const timeout = timeoutMs ? encode([[1, Math.floor(timeoutMs / 1000)], [2, (timeoutMs % 1000) * 1e6]]) : null;
  return encode([
    [1, encodeDigest(commandDigest)],
    [2, encodeDigest(inputRootDigest)],
    [6, timeout],
    [7, doNotCache],
    [10, platform && Object.keys(platform).length ? encode(properties(platform)) : null],
  ]);
}

export function decodeAction(bytes) {
  const fields = decode(bytes);
  const timeout = first(fields, 6);
  const duration = timeout ? decode(timeout) : null;
  return {
    commandDigest: decodeDigest(first(fields, 1)),
    inputRootDigest: decodeDigest(first(fields, 2)),
    timeoutMs: duration ? (first(duration, 1) ?? 0) * 1000 + Math.floor((first(duration, 2) ?? 0) / 1e6) : 0,
    doNotCache: first(fields, 7) === 1,
  };
}

/**
 * An ActionResult. Captured streams the server returned inline come back in
 * `stdoutRaw` and `stderrRaw`; output files map their path to a digest.
 */
export function decodeActionResult(bytes) {
  const fields = decode(bytes);
  const outputs = {};
  for (const entry of all(fields, 2)) {
    const file = decode(entry);
    outputs[text(first(file, 1))] = decodeDigest(first(file, 2));
  }
  const directories = all(fields, 3).map((entry) => text(first(decode(entry), 1)));
  const digest = (field) => (first(fields, field) ? decodeDigest(first(fields, field)) : null);
  return {
    exitCode: first(fields, 4) ?? 0,
    stdout: digest(6),
    stderr: digest(8),
    stdoutRaw: first(fields, 5) ?? null,
    stderrRaw: first(fields, 7) ?? null,
    outputs,
    outputDirectories: directories,
  };
}

export function encodeActionResult({ exitCode, stdout, stderr, outputs }) {
  return encode([
    ...Object.entries(outputs).sort(byName)
      .map(([path, digest]) => [2, encode([[1, path], [2, encodeDigest(digest)]])]),
    [4, exitCode],
    [6, stdout ? encodeDigest(stdout) : null],
    [8, stderr ? encodeDigest(stderr) : null],
  ]);
}

/** A google.rpc.Status as `{ code, message }`. */
export function decodeStatus(bytes) {
  const fields = decode(bytes ?? new Uint8Array());
  return { code: first(fields, 1) ?? 0, message: text(first(fields, 2)) };
}

export const encodeStatus = ({ code, message }) => encode([[1, code], [2, message]]);

export function statusError(status, what) {
  return new StruoError(`${what} failed with gRPC status ${status.code}${status.message ? `: ${status.message}` : ""}`);
}
