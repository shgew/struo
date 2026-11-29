---
title: Turborepo default builds and graph fingerprints
date: 2026-11-28
---

Targetless `struo build` in a Turborepo workspace now selects `build` tasks
and their prerequisites without running unrelated test or lint tasks.

`struo query graph-fingerprint` no longer hashes untracked Git-ignored files
in Turborepo packages, such as files generated at install time. Tracked files
and explicitly declared inputs that match the graph's sources still count.
