---
title: Xcode builds skip Swift-only header search directories
date: 2026-12-02
---

Struo no longer searches for Clang headers next to unrelated Swift files in imported Xcode targets. Project header maps and explicitly configured header search paths still work.
