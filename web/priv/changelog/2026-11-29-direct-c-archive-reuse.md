---
title: C and C++ archives can stay cached after recompilation
date: 2026-11-29
---

Set `deterministic_archive = true` on `c_library` when the archiver uses
only the declared objects, options, and environment. Struo can then reuse
the archive when recompilation produces the same objects. Unconfigured
targets keep their existing cache behavior. C++-only libraries no longer
require a separate C compiler probe.
