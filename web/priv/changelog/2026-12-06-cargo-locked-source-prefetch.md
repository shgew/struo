---
title: Download locked Cargo sources while dependencies are being selected
date: 2026-12-06
---

On a build with empty caches, Struo used to wait for dependency selection to
finish before it requested the first crate archive. A `Cargo.lock` already
names the version every dependency edge selects, so that wait was avoidable.

When a lockfile pins registry packages, Struo now reads the version graph
from it, applies the same feature and platform activation that selection
uses, and starts downloading the sources of the resulting compile units as
soon as the registry index has answered. Selection runs alongside and still
decides what is built. Each workspace package demands only the sources its
own compile units reach, so building one package does not prefetch for the
others.

Building Helix with empty caches, the prediction names exactly the 240
sources selection goes on to request, and none of the 79 other locked
packages, such as the crates for other platforms. A lockfile that
selection cannot follow only means fewer sources start early. Lock updates,
and workspaces whose lockfile pins no registry package, are unchanged.

The new [`cargo_source_set`](/reference/prelude/cargo_source_set) target kind
groups the predicted sources of one workspace package.
