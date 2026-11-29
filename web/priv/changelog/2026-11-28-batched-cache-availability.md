---
title: Fewer shared-cache round trips
date: 2026-11-28
---

Struo clients and `struo cache serve` now negotiate batched availability checks
for cached outputs. This reduces metadata round trips when a shared cache is
far from the build machine. Other HTTP and WebDAV servers keep using ordinary
HEAD requests.

Output publication checks multiple blobs together and uploads missing content
concurrently within the existing transfer, memory and staging budgets. Duplicate
references are checked once, and result records still wait for their content.
Evicted content remains a cache miss, and downloaded blobs retain their size
and digest verification.
