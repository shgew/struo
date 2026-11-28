---
title: JavaScript builds no longer share a temporary directory
date: 2026-11-28
---

On Unix, each `javascript_build` execution now gets its own temporary directory
by default. Concurrent package builds no longer touch the same default Metro
cache when they run Expo exports.
