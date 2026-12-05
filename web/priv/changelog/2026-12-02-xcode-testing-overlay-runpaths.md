---
title: Keep build-machine testing paths out of app frameworks
date: 2026-12-02
---

Xcode frameworks that import a bundled module such as `XCTestDynamicOverlay`
no longer pick up Xcode's testing runpaths just because the module name starts
with `XCTest`. Frameworks that actually import XCTest keep the search paths
they need.
