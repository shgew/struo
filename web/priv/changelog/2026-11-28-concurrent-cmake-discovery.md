---
title: Keep concurrent CMake discovery from racing
date: 2026-11-28
---

Concurrent graph loads reuse one CMake discovery tree instead of racing to
remove and reconfigure it. Running two graph queries at the same time no
longer causes either to lose the CMake metadata it needs.
