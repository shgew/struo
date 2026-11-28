---
title: Dockerignore exceptions no longer invalidate unrelated directories
date: 2026-11-28
---

A `.dockerignore` exception such as `!dist/**/app` no longer pulls unrelated ignored directories like `site/` into Struo's image inputs. BuildKit still applies the complete ignore rules.
