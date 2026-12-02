---
title: Parallel Swift compilation for mixed Xcode targets
date: 2026-12-02
---

Eligible Xcode apps, app extensions, and mixed frameworks now batch Swift object compilation and emit the Swift module and Objective-C compatibility header separately. Swift compilation no longer waits for local Clang objects, and editing a linker response file no longer invalidates Swift compilation on the split path.
