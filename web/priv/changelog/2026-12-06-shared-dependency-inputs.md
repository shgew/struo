---
title: Pass dependency outputs to dependents without merging them again
date: 2026-12-06
---

A target can read the outputs of every target it depends on, directly or
through other targets. Struo used to hand each target that set by merging the
complete set of every direct dependency, on the thread that schedules work. In
a graph where dependencies share most of what they depend on, almost every
entry was merged many times over.

Each finished target now records only what it added to the outputs below it,
and a target collects those records once, on the task that builds it. Building
Helix with empty caches spent 1.25 seconds of the scheduling thread's time on
these merges and now spends 0.04. An edit to a leaf crate builds about 0.15
seconds sooner. Cache keys and recorded outcomes are unchanged, so existing
caches stay valid. This applies to every toolchain.
