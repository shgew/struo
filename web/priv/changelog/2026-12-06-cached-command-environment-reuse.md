---
title: Keep no-op builds fast when an unrelated environment variable changes
date: 2026-12-06
---

A build that had nothing to do used to revalidate the whole graph whenever any
inherited environment variable differed from the previous run, including ones
no tool reads, such as `OLDPWD` after changing directory or the variables a
different launcher sets. The toolchain probes behind a build, those recorded
by `host_cached_command` and the `host_command` probes of target analysis, now
run again under the new environment instead. When their output is unchanged,
the build receipt and the stored graph stay valid, and Struo remembers that
environment so the probes do not run again under it. A variable that does
change a probe's output still invalidates everything derived from it.

The whole-environment check still applies to workspaces whose tools resolve
through mise, to graph resolvers that run `host_command`, and to target kinds
that call `host_environment_sha256()` or declare actions that inherit the
parent environment.
