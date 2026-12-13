---
title: Bazel remote caches accept HTTP URLs and read-only mode
date: 2026-12-13
---

The `reapi` provider now works like Bazel's `--remote_cache`. A `grpc://` or
`grpcs://` URL uses the gRPC Remote APIs, and an `http://` or `https://` URL
uses Bazel's HTTP cache protocol, so servers such as bazel-remote's HTTP port
work without switching providers.

`read_only = true` and `STRUO_CACHE_READ_ONLY=1` now stop Struo from
publishing to `reapi` and Tuist caches, as they already did for HTTP and object
storage caches. Use them for jobs that run untrusted code, such as pull
requests from forks.

A `reapi` cache can also be configured directly as `[cache_provider]` or as a
personal default in `~/.config/struo/config.toml`, and `username_env` and
`password_env` send basic credentials to services that need them.
