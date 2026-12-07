---
title: Store managed-state executables without compressing them
date: 2026-12-07
---

With `[local_execution_state]` enabled, Struo compressed every final Rust
executable into the local cache after each compile. For ripgrep's 55 MB debug
`rg` under a two-CPU limit, that compression took about 0.1 seconds of every
edit on a single worker.

A stateful output that nothing else in the build reads is now stored in the
local cache uncompressed, under the same digest. An edit to a leaf crate of
ripgrep that rebuilds `rg` finishes about 0.07 to 0.08 seconds sooner. A
deleted or changed executable, or a revert to an earlier source version, is
still restored from the cache without compiling. These blobs take about four
times the disk of compressed ones, and automatic collection still keeps
the local cache within `[local_cache] max_size`. Libraries that other crates consume are captured as before.
