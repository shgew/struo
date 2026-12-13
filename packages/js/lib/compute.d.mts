/** A Remote Execution API digest: SHA-256 hex and size. */
export interface Digest {
  hash: string;
  sizeBytes: number;
}

export interface RemoteAction {
  argv: string[];
  env?: Record<string, string>;
  /** Working directory relative to the input root. */
  cwd?: string;
  /** Paths relative to the input root, mapped to content or a digest from putBlob. */
  inputs?: Record<string, string | Uint8Array | ArrayBuffer | Digest>;
  /** Files the command produces, relative to the working directory. */
  outputs?: string[];
  /** Platform properties, such as `{ OSFamily: "linux", Arch: "aarch64" }`. */
  platform?: Record<string, string>;
  timeoutMs?: number;
  cachePolicy?: "readWrite" | "writeOnly" | "off";
}

export interface RemoteResult {
  exitCode: number;
  stdout: Digest | null;
  stderr: Digest | null;
  /** Output files by path, including the files inside output directories. */
  outputs: Record<string, Digest>;
  /** Declared outputs that the command produced as directories. */
  outputDirectories: string[];
}

export interface Run {
  actionDigest: Digest;
  /** Whether the result came from the action cache without running the command. */
  cached: boolean;
  result: RemoteResult;
}

export interface ComputeOptions {
  /** gRPC-web endpoint of a Remote Execution API service. */
  url: string;
  instanceName?: string;
  /** Sent with every call, such as an authorization header. */
  headers?: Record<string, string>;
  /** Replaces the global fetch, such as workerFetch(worker) for an executor in a Web Worker. */
  fetch?: (url: string, init: RequestInit) => Promise<Response>;
}

export class Compute {
  constructor(options: ComputeOptions);
  putBlob(bytes: string | Uint8Array | ArrayBuffer, options?: { signal?: AbortSignal }): Promise<Digest>;
  getBlob(digest: Digest, options?: { signal?: AbortSignal }): Promise<Uint8Array>;
  run(action: RemoteAction, options?: { signal?: AbortSignal }): Promise<Run>;
}

export interface CommandContext {
  argv: string[];
  env: Record<string, string>;
  cwd: string;
  /** Input files by path relative to the input root. */
  files: Map<string, Uint8Array>;
  signal: AbortSignal;
}

export interface CommandResult {
  exitCode?: number;
  stdout?: string | Uint8Array;
  stderr?: string | Uint8Array;
  /** Produced files by path. Only declared outputs, and files under declared output directories, are kept. */
  files?: Record<string, string | Uint8Array>;
}

export interface Executor {
  readonly stats: { executions: number; cacheHits: number };
  fetch(url: string, init?: RequestInit): Promise<Response>;
}

/** A Remote Execution API executor with in-memory storage, whose commands are JavaScript functions. */
export function createExecutor(options: {
  commands: Record<string, (context: CommandContext) => CommandResult | Promise<CommandResult>>;
  /** Largest batch call the executor accepts. Defaults to 4 MiB. */
  maxBatchBytes?: number;
}): Executor;
/** Answer gRPC-web requests that workerFetch posts, from inside a Web Worker. */
export function serveWorker(executor: Executor, scope?: { addEventListener: Worker["addEventListener"]; postMessage: Worker["postMessage"] }): void;
/** A fetch function that sends Compute's calls to a worker running serveWorker. */
export function workerFetch(worker: Worker): (url: string, init: RequestInit) => Promise<Response>;
