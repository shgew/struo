---
title: Build inventoried Xcode package targets
date: 2026-12-04
---

You can select a generated Xcode package target from a build inventory in a
fresh `struo build` invocation. Struo resolves the owning package catalog before
looking up the requested target, including package macros and their host tools.
Read-only queries still require valid settled graph evidence and do not run
dependency discovery.
