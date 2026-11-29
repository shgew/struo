---
title: Resolve dependencies as build graph actions
date: 2026-11-29
---

Struo's graph-owned dependency adapters select packages in Starlark and acquire
metadata and sources through graph actions. A consumer can start once its
selected dependencies are ready while unrelated downloads continue.

Graph modules can defer target definitions until declared producers finish,
retain dependency evidence for later queries, and propose native lockfile
updates without modifying source files during a build. Apply an inspected
proposal with `struo edit sources`; publication checks the original inputs.

The adapters support documented subsets of their native formats. Unsupported
selection rules fail instead of invoking a native dependency solver. Native
tools still compile sources, verify pinned acquisitions, and evaluate supported
executable declarations. Uncached declaration evaluation does not authorize
affected-test exclusions or lock publication without complete evidence.

See the [ecosystem guide](/guide/graph/ecosystems) and each target-kind reference
for supported inputs, update modes and limits.
