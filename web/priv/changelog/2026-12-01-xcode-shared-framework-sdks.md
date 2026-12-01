---
title: Xcode frameworks shared across SDKs
date: 2026-12-01
---

Struo now builds a shared Xcode framework for each SDK that needs it, so an iOS
app and its watchOS companion can link the same target without using the wrong
binary. A standalone framework build keeps its usual SDK.
