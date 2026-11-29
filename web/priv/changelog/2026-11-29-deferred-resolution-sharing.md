---
title: Reduce deferred dependency resolution overhead
date: 2026-11-29
---

Deferred dependency resolution shares each live request across its promised
targets instead of copying its metadata. Completed rounds retain compact
fingerprints for conflict detection, and shared requests avoid repeated deep
comparisons. Distinct requests still receive full conflict checks.

Continuation graphs no longer produce duplicate analysis-memo records. Settled
graphs remain eligible for memoization and replay, including at smaller memory
budgets. These changes reduce resolution overhead; they do not impose a hard
process-memory limit or change dependency selection.
