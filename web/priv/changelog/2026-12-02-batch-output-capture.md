---
title: Faster capture for actions with many small outputs
date: 2026-12-02
---

Struo now reads small action outputs once and writes them to the local cache in
batches, reducing the cost of caching generated resources and other small files.
Cached outputs retain their contents and file modes.
