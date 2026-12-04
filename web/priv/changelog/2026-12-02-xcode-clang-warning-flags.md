---
title: Honor Xcode compiler warning settings
date: 2026-12-02
category: Fixes
---

Struo honors native Xcode Clang and Swift warning settings, including inherited `WARNING_CFLAGS` for C-family sources. Warnings you suppress in Xcode no longer flood Objective-C builds with the same diagnostics.
