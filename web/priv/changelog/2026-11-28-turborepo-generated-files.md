---
title: Generated files no longer invalidate Turborepo builds
date: 2026-11-28
---

Struo skips Nitro's `node_modules/.nitro` scratch directory when hashing
Turborepo task inputs. Graph fingerprints also stay stable when a task
creates files that Git ignores, such as TypeScript's incremental cache.
Tracked source files still contribute to the fingerprint even if they match
an ignore rule.
