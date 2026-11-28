---
title: Swift package build-tool targets have portable graph paths
date: 2026-11-28
---

SwiftPM build-tool targets record the package and dependency checkout directories
relative to the workspace, rather than hashing their absolute paths into the graph.
