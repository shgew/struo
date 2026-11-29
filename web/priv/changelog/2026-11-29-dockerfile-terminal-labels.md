---
title: Auto Dockerfile builds can export trailing labels in one step
date: 2026-11-29
---

Auto Dockerfile builds can apply a trailing group of `LABEL` instructions
during the final image export instead of starting a separate Buildx build.
The preceding filesystem snapshot stays independently cacheable.
