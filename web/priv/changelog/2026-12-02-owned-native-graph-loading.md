---
title: Struo-owned Go and Turborepo graph loading
date: 2026-12-02
---

Struo now loads native Go package imports and Turborepo task graphs without
calling their native graph-loading commands. Native compilers and task runners
still execute builds and tests.

For Go, building the native root settles test-only dependencies without
compiling test binaries. Subsequent read-only queries include those test
targets. Package selection follows the configured platform, tags and cgo mode.
Exact module metadata uses checksum-verified proxy responses without downloading
unused source archives. Direct VCS metadata and unsupported configuration
settings report explicit errors.

For Turborepo, Struo reads workspace declarations, package dependencies and
task configuration, including inherited settings and task relationships.
Unsupported configuration stops graph loading instead of returning a partial
graph or invoking a native loader.

Cargo dependency overrides and artifact dependencies, unsupported Yarn layouts
and conditions, and ambiguous Dockerfile contexts now report errors instead of
loading an approximate graph. Dockerfile instruction snapshots require direct
bases pinned to a single-image manifest digest and a literal platform. Struo
uses crane to verify the base configuration for that identity and platform;
mutable tags, multi-platform indexes and unknown configuration fail before
snapshots. Select `execution_mode = "buildkit"` explicitly to execute the whole
recipe when those requirements cannot be met.

These changes do not establish complete native compatibility for other
toolchains.
