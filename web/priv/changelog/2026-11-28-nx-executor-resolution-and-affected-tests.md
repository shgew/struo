---
title: Nx executor resolution and affected tests
date: 2026-11-28
---

Struo runs Nx plugin executors even when pnpm does not expose `@nx/devkit` at the workspace root. Generated packages that Nx declares as outputs no longer double as installed inputs. `struo query affected-tests` follows workspace-relative Nx named inputs instead of selecting every Nx suite for files that no project owns or names.
