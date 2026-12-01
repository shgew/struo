---
title: Track versioned Swift manifests and compiled test inventories
date: 2026-11-28
---

Native Swift package discovery now includes `Package@swift-*.swift` files in
graph fingerprints. Changes to those files select the package's first-party
tests instead of falling back to generic path ownership.

Apple test bundles no longer report cases excluded by conditional compilation
when the native runner reports a complete inventory. This includes empty XCTest
suites and bundles that run both XCTest and Swift Testing cases.
