---
title: HTTP caches can use Bazel's remote cache layout
date: 2026-12-13
---

Set `layout = "bazel"` on an `http_cache` provider to share Struo results
through a Bazel HTTP remote cache, such as bazel-remote's HTTP port. These
servers accept only Bazel's `ac/` and `cas/` paths and rejected Struo's own
layout. Struo's entries sit beside Bazel's without colliding.
