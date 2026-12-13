---
title: The Rust SDK runs actions remotely
date: 2026-12-13
---

The `struo` crate can now run a command on a remote execution provider from
your own program. `Compute::run` takes a command, its inputs by content
digest, the outputs it declares, and the CPUs, memory, and timeout it needs.
It returns a cached result when one exists, and otherwise runs the command on
the first provider in your pool whose declared limits meet the request. An
action never runs on another platform than it asked for: an action can ask
for `linux/aarch64`, and only providers that declare it, such as a Bazel
Remote APIs fleet with `Arch = "aarch64"`, receive it. A request for more CPUs
or memory goes only to providers that declare a large enough machine, such as
Tuist and Docker, unless the action accepts providers of unknown size.

`Cache::put_tree` stores a file or directory as an input, and
`Cache::get_tree` restores an output. A per-action cache policy turns caching
off for commands that are not reproducible. See
[run actions remotely](/guide/sdk/rust#run-actions-remotely).
