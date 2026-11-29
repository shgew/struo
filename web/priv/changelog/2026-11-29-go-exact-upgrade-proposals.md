---
title: Preview exact Go dependency upgrades in the graph
date: 2026-11-29
---

Go requirement previews can now request exact upgrades of already declared
standalone dependencies through `go_module_resolution.upgrade_versions`.
Struo selects versions in the graph, authenticates exact acquisitions with Go,
and produces native `go.mod` and `go.sum` proposals. Applying them remains a
separate guarded source transaction.

Legacy unpruned graphs preserve existing transitive version floors. Requests
that conflict with minimum version selection fail instead of silently choosing
a different version. This does not implement full `go get`, import-derived
`go mod tidy` or `go work sync`, version queries, or explicit downgrades.

The reference also documents the generated Go metadata, settled graph, package
probe and consumer dependency-cache target kinds.
