---
title: Complete inputs and stderr for cached discovery
date: 2026-11-28
---

Starlark modules can now pass directory inputs to `host_cached_command`. Recursive
tree digests invalidate discovery output when directory contents change, so probes
can declare complete tool distributions rather than individual launcher files.

The optional `merge_stderr = True` argument appends standard error to the returned
output, matching `host_command`. Stream merging and exit-check policies select
separate persisted slots, keeping checked calls isolated from unchecked answers.
