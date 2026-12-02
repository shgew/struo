---
title: Dockerfile discovery skips templates
date: 2026-12-02
---

Struo no longer discovers named Dockerfiles ending in `.template` or `.tmpl`
as image targets. It discovers the rendered Dockerfiles instead. If a rendered
recipe uses one of those suffixes, you can still declare it explicitly.
