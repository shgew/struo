---
title: Share more work between checkouts of one repository
date: 2026-12-06
---

A second clone or Git worktree that shares a cache with the first used to
resolve its dependency graph again and recompile more than it needed to.

A build now shares the graph that resolving deferred dependencies settled into
with the other checkouts that use the same cache directory. A checkout whose
manifests, lockfiles and observed host state match takes that graph instead of
resolving it round by round, checks it at its own path the way it checks its
own, and keeps it for read-only queries. This applies to every toolchain that
resolves dependencies through deferred discovery. A graph that names its
checkout in a way that cannot be rewritten exactly is not shared.

Two things made Cargo results miss the cache in another checkout.

A crate that reads a path through `env!` had its cached result kept in the
checkout that built it, whatever the path named. That covered every library
that includes generated code with
`include!(concat!(env!("OUT_DIR"), "/generated.rs"))`, such as `serde`,
`serde_core` and `thiserror`, and with them most of a dependency graph. A path
below the build output directory now keeps the result in its checkout only
when one of the action's outputs contains the checkout path. A path to a
source location, such as `env!("CARGO_MANIFEST_DIR")` in a workspace crate,
still does.

Build scripts that compile C or C++ through a release of the `cc` crate that
predates Cargo's `CARGO_TRIM_PATHS_REMAP` wrote the checkout path into their
objects, so every crate that links them missed the cache in another checkout.
A build script that depends on `cc`, `cmake`, or `autotools` and compiles for
the host now also receives `-ffile-prefix-map` through `CFLAGS_<target>` and
`CXXFLAGS_<target>`, when the host compiler accepts the flag and the script's
environment sets no flags for that language.

In a second worktree of Helix with a warm local cache, 31 actions used to run
again, including every workspace crate, after about four seconds of dependency
resolution. Four run now: the build script of `tree-house-bindings`, which
reads `env!("CARGO_MANIFEST_DIR")`, compiled and run for the host and the
target. On a 16-core Linux machine the build fell from about 15 seconds to
about 1.9.

Expanding a glob no longer resolves every matched file through the filesystem
one path component at a time. The walk follows no links, so one resolution of
the directory it starts from places every regular file below it, and only the
links it meets are resolved individually. Validating Helix's stored graph made
about 127,000 `readlink` calls before and makes about 5,700 now.
