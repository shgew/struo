---
title: Xcode Swift 6 flags and Swift package resource paths
date: 2026-11-28
---

Struo now omits redundant upcoming-feature flags when building Xcode targets in
Swift 6 mode. Swift package resource paths can contain `..` when the normalized
path stays inside the package. Xcode synchronized groups also include WAV and
CAF audio and OpenType and TrueType fonts in the bundle.
