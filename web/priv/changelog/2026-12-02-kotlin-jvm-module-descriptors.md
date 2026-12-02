---
title: Kotlin JVM module descriptors
date: 2026-12-02
---

Kotlin JVM libraries can now package a Java module descriptor in a
multi-release JAR. Set `java_module_name` to the name in the versioned
`module-info.java` and declare Java module dependencies with
`java_module_deps`. Other compile dependencies stay on the classpath.
