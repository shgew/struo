---
title: Xcode runtime search paths
date: 2026-12-01
---

Struo now passes Xcode's `LD_RUNPATH_SEARCH_PATHS` to the linker in order,
including inherited paths, referenced lists, and paths that contain spaces.
App extensions can use this setting to find frameworks in their containing app.
