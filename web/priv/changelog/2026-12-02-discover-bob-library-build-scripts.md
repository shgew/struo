---
title: Discover React Native library builds declared in package.json
date: 2026-12-02
---

Struo now discovers React Native Builder Bob libraries that declare `build: "bob build"`, in addition to libraries that use `prepack`. For a standalone package that also declares the same `prepare` command without companion hooks, Struo builds the library once as a separate target rather than running `prepare` during dependency materialization.
