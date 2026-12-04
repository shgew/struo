---
title: "Retain debug information for Swift frameworks"
date: 2026-12-03
---

Swift-only frameworks now honor `emit_dsym`, including frameworks resolved from
native Xcode projects. Their compile actions emit DWARF and retain the objects
needed by the framework's debug map in batch and whole-module builds. Handwritten
targets retain explicit Swift debug flag precedence. Resolved Xcode targets match
native ordering, with the selected debug format applied after authored flags.

Native Xcode libraries and frameworks now honor debug-generation opt-outs too.
Disabling `GCC_GENERATE_DEBUGGING_SYMBOLS` or leaving the debug information
format empty omits default Swift debug generation, matching the native build.

Native Xcode libraries, applications and extensions also track nested Swift
compiler response files when caching compilation, even with debug generation
disabled. Response-only edits no longer reuse stale library products.
