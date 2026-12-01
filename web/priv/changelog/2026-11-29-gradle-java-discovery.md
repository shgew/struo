---
title: Native Gradle Java compilation discovery
date: 2026-11-29
---

Supported single-project Gradle Java-library projects can expose `compileJava` without a hand-written dependency graph. Gradle exports declarations offline; Struo selects Maven dependencies in the graph and invokes `javac` when the compile classpath is ready. Runtime-only dependencies do not block compilation, and no Kotlin installation is required.

This first discovery surface produces a classes-only archive, not Gradle's full build lifecycle. Resources, configured JARs, tests, external plugins and multiproject builds remain unsupported. Native executable evaluation remains uncached; affected queries and native-derived lock publication still fail closed.
