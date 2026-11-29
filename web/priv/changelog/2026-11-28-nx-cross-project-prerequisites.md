---
title: Nx tasks run their project-qualified prerequisites
date: 2026-11-28
---

Struo now schedules Nx prerequisites written as `project:target`, including
target names that contain a colon, such as `tools:build:self`. An exact
target name in the current project still takes precedence.
