---
title: Resolve implicit cross-project package dependencies
date: 2026-11-28
---

Native Xcode graphs now recover dependencies expressed through Copy Files
references to workspace products, including the install-only dependency phases
Tuist generates for static package targets. Package consumers receive their
dependency edges even without an explicit target dependency.

Graph reproductions retain Tuist-generated package projects and redacted
checkout sources without including unrelated package caches. Custom native
project modules can declare narrow `export_roots` for graph metadata inside
otherwise excluded directories.
