---
title: Xcode builds resolve staged framework headers and module maps
date: 2026-12-02
---

Struo resolves Xcode build-products search paths to the selected XCFramework slice, so Swift and Objective-C can find headers outside a prebuilt framework's standard `Headers` directory.
Explicit Swift and Clang module-map flags also resolve to either the selected XCFramework slice or the module map produced by a source-built framework dependency.
