---
title: Cargo workspace changes select all member tests
date: 2026-11-28
---

`struo query affected-tests` now selects every first-party Cargo test when
the workspace manifest, lockfile, Cargo configuration, or Rust toolchain file
changes. A workspace whose root is itself a package could previously miss
members that inherit settings from the root but do not depend on its crate.
