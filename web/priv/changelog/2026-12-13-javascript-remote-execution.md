---
title: Run actions remotely from Node.js and the browser
date: 2026-12-13
---

The `@tuist/struo` npm package can now run actions remotely. In Node.js,
`Compute.run` uses the same placement as the Rust SDK: it returns a cached
result when one exists and otherwise picks the first execution provider that
declares enough CPUs, memory, and the right platform. An `AbortSignal` cancels
the action, and waiting never blocks the event loop.

Browsers get their own entry point, `@tuist/struo/browser/compute`, which
talks to any Bazel Remote APIs service over gRPC-web. A web page can upload
inputs, reuse cached results, and run commands on a remote fleet, with no
server of your own in between.

The executor can live in the browser too. `createExecutor` answers the same
calls from a Web Worker and runs commands you write as JavaScript functions,
so a page can try the whole loop before it points at real machines. The
[browser compute example](https://github.com/tuist/struo/tree/main/packages/js/examples/browser-compute)
shows it: run a command, watch the worker execute it, then run it again and
get the answer from the cache in a few milliseconds. See
[remote execution in the browser](/guide/sdk/javascript#remote-execution-in-the-browser).
