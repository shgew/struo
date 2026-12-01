---
title: Notice same-second edits in shared CMake trees
date: 2026-11-29
---

With CMake 3.23 or later and a filesystem that reports fractional modification
times, Struo notices same-size edits made within one second when validating a
shared build tree. This lets an always-run CMake target refresh copied test
data even when Ninja's dry run reports the same commands.
