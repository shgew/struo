---
title: Keep querying a workspace when one project needs tools this host lacks
date: 2026-12-05
---

A native project whose resolver needs a tool the host does not have, such as an
Xcode project on Linux, no longer makes `struo query targets` fail for the whole
workspace. The project stays in the listing, marked as not loaded, and the rest
of the workspace lists as usual. A bare `struo build` or `struo build --all`
skips it with a warning, naming it still fails with the missing-tool diagnostic,
and `struo query validate-workspace` reports it. Every other loading failure
still stops the listing.
