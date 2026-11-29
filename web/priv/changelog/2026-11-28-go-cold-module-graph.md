---
title: Go discovery loads cold graphs and test dependencies
date: 2026-11-28
---

Struo can discover a Go module even when its cache is missing manifests for
requirements that no package imports. Graph-owned acquisition authenticates
those manifests through the configured Go proxy and checksum policy before
offline package discovery. Builds still require pinned source checksums.

Discovered Go tests also track first-party packages imported from `testdata`,
without adding those packages' own tests to the default suite. A short alias for
test scratch space keeps Unix domain socket paths usable in deep checkouts.
