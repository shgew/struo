---
title: Cargo graphs with large feature tables
date: 2026-12-05
---

Struo now reads each Cargo package's feature table once per resolution instead
of every time another dependent enables more of its features. Workspaces that
pull in crates with thousands of features, such as Tauri apps that depend on the
`objc2` and `windows` bindings, no longer run out of graph resolution work
before their compilation units are known.
