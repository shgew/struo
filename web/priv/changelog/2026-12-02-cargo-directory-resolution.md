---
title: Cargo directory source resolution
date: 2026-12-02
---

Struo now resolves registry dependencies from Cargo's configured directory
sources without invoking Cargo's resolver. It retains compatible native lockfile
pins and snapshots each selected package as a separate graph action. Dependent
compilation can proceed when its source snapshots are ready.

Before compiling a captured package, Struo checks its selected manifest,
checksum metadata, and present declared file checksums. Directory sources must
stay inside the workspace and cannot contain symlinks. Lockfile updates remain
explicit proposals applied through `struo edit sources`, with guards against
changed manifests and newly available package candidates.
