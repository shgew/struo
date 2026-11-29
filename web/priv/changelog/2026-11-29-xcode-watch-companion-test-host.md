---
title: Fix Xcode test hosts with watchOS companion apps
date: 2026-11-29
---

Struo now uses the iOS app designated by Xcode as the host for unit and UI
tests, even when that app depends on a watchOS companion. Both test bundles
can build without treating the watch app as a second test host.
