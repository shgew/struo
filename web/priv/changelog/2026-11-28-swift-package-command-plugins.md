---
title: Swift package build products match the manifest
date: 2026-11-28
---

An exported command plugin no longer blocks a Swift package build with a
missing target error. Struo builds the package's supported products; use
Swift Package Manager to invoke its command plugins.

The package build now includes implicit executable products, such as examples
declared as `executableTarget` entries without a separate product declaration.
