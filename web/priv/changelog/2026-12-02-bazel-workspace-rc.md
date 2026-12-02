---
title: Bazel workspace rc options in graph analysis
date: 2026-12-02
---

Struo reads supported unconditional `.bazelrc` options for Java, C++, and package loading without a `struo.toml`. Build analysis and configured-output lookup use the same settings. Imports, named configs, and unsupported flags still fail explicitly.
