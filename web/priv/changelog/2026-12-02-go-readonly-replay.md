---
title: Read-only Go graph replay on macOS
date: 2026-12-02
---

After building or testing a native Go workspace, Struo can replay its settled
graph in read-only queries on macOS using a supported native Go installation.
The recorded bootstrap follows macOS's default Go configuration location,
explicit `GOENV` overrides and `GOENV=off`.

Changes to recorded configuration or toolchain inputs invalidate replay instead
of returning stale targets. Unsupported configurations continue to report an
incomplete graph rather than invoking a native graph loader.
