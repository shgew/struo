---
title: Go package discovery no longer requires unused module archives
date: 2026-12-02
---

Struo no longer requires an archive checksum for a transitive module just
because its name prefixes a package import in a standalone Go module with
graph pruning. Modules that Go needs to resolve the import still require
authenticated source archives.
