---
title: Verified file downloads and lighter Kotlin compiler support
date: 2026-11-29
---

Starlark modules can use `download_file` to declare checksum-pinned HTTP or HTTPS
downloads as regular file outputs. Downloads stream through bounded staging and
replace the destination only after SHA-256 verification succeeds. Authentication
is read from a named environment variable during execution, not stored in the
action declaration or cache key.

Managed Kotlin/JVM compilation now consumes its compiler-support JARs directly
instead of expanding them into thousands of files. Both post-compilation input
checks remain, with less filesystem work to verify the same support artifacts.
Existing state is reset when its support layout changes.
