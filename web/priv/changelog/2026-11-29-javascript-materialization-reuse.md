---
title: Reuse unchanged JavaScript package materialization
date: 2026-11-29
---

JavaScript dependencies without approved install hooks now reuse their
content-keyed package outputs instead of running a materialization command on
every build. Deleted outputs can be restored from the cache. Changed package
contents, dependency outputs, authorization, declared environment or toolchain
identity invalidate reuse.

Approved lifecycle scripts still run under read-only workspace confinement with
network access denied. Their results remain uncached because arbitrary scripts
can read undeclared files and invoke host tools.
