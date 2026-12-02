---
title: Xcode Clang applications and macOS system extensions
date: 2026-12-02
---

Struo can build native Xcode application targets that have C, C++, or
Objective-C sources and no Swift sources. macOS system extensions build as
`.systemextension` bundles. Struo embeds them in the host application when its
Xcode Copy Files phase selects them. Native discovery signs these builds ad hoc,
so the signed bundle is not ready for system extension activation.
