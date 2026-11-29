---
title: Run Java-only tests for Kotlin JVM libraries
date: 2026-11-28
---

`kotlin_jvm_test` now accepts a source set containing only Java files. It
compiles them with `javac` and uses the same test discovery and runner as
Kotlin and mixed-language suites.

On a cache hit, Kotlin JVM tests no longer clean or recreate the compiler's
output directories before restoring results.
