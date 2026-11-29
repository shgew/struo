---
title: Invalidate ShellSpec results when workspace options change
date: 2026-11-29
---

`shellspec_test` now tracks regular `.shellspec` and `.shellspec-local`
files at the workspace root for non-coverage runs. Adding or editing those
files no longer reuses a result from a different configuration. Linked options
bypass Struo's action cache so edits behind a link cannot replay an old result
from that cache.
