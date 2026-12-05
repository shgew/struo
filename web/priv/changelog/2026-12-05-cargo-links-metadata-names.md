---
title: Cargo build scripts receive links metadata under Cargo's variable names
date: 2026-12-05
---

A package with a `links` key can pass metadata to the build scripts of the
packages that depend on it, such as `cargo::metadata=a:b=c`, which Cargo
exposes as `DEP_<LINKS>_A:B`. Cargo uppercases the names and turns only `-`
into `_`, so `:` and `.` stay in them. Struo exported these values through the
shell, which rejects such names, so the build stopped before the dependent
build script ran, as with Tauri plugins. Struo now passes links metadata to
the build script with `:` and `.` kept in the name, as Cargo does. Passing
these values requires a workspace path without `=`; in such a path, the build
script step fails with an error that says so.
