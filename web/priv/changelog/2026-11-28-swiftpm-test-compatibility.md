---
title: SwiftPM test compatibility
date: 2026-11-28
---

Swift package libraries can import dependencies that use Swift Testing or XCTest, including libraries
built for a macro host. In a mixed XCTest and Swift Testing bundle, a test
declared in mutually exclusive compiler branches no longer produces duplicate
test results.
