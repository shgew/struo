---
title: Reuse Cargo registry platform validation
date: 2026-11-29
---

Cargo dependency resolution reuses platform-expression validation across versions
in the same registry response. Repeated expressions no longer exhaust the work
budget unnecessarily. Dependency fields remain independently validated, and
invalid expressions or exhausted work budgets retain their existing handling.
