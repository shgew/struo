---
title: Builds that replay their analysis skip compiling target kinds
date: 2026-12-07
---

Every build compiled the target kind modules it used before doing anything
else, even when every target's analysis then replayed from a stored record
and the modules never ran. For a Rust workspace that is about a megabyte of
Starlark and about 35 milliseconds of every warm build.

Struo now compiles them the first time an analysis or a graph expansion runs.
Until then, target kind attributes, dependencies and flags come from the
schemas Struo already stores for the same modules and the same Struo build,
so a graph is validated exactly as before. On ripgrep with
`[local_execution_state]` enabled, an edit to a leaf crate that rebuilds `rg`
finishes about 0.04 seconds sooner, as do restores of a deleted or changed
`rg`. A build that does analyze a target compiles the modules then, at the
same cost as before.
