---
title: Turborepo package manifest cache invalidation
date: 2026-12-02
---

Turborepo tasks now invalidate cached builds when a package manifest changes,
even if the task also declares that manifest as an output. This prevents a
cache hit from restoring a build made with an older manifest.
