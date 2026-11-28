---
title: Go discovery loads cold graphs and test dependencies
date: 2026-11-28
---

Struo can discover a Go module even when its cache is missing manifests for
requirements that no package imports. Discovery lets Go fetch those manifests
using its configured proxy before snapshotting the inputs for offline builds.

Discovered Go tests also track first-party packages imported from `testdata`,
without adding those packages' own tests to the default suite. A short alias for
test scratch space keeps Unix domain socket paths usable in deep checkouts.
