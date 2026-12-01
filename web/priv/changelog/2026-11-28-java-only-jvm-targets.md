---
title: "Java-only Kotlin JVM libraries and multi-release JARs"
date: 2026-11-28
---

Kotlin JVM libraries and binaries now accept Java-only sources. Struo compiles
them directly with `javac`, so Java helper libraries no longer need Kotlin stubs.

Kotlin JVM libraries also support multi-release JARs and resource directories.
The library compiles each release's Java sources against the base classes and
packages the versioned classes and resources in the same cacheable JAR.
