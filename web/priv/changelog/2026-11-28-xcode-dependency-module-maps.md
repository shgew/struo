---
title: Reuse authored Xcode dependency module maps
date: 2026-11-28
---

Struo now reuses authored dependency module maps referenced by `extern module`
declarations in Xcode compiler-supplied maps. This avoids generating a second
definition of the same C module, which caused `redefinition of module` errors
when compiling dependent targets.

Reuse follows each target's dependency graph. Unrelated targets keep their own
module maps, and targets without a supplied map keep the generated-map behavior.
