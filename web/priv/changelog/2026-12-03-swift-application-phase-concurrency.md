---
title: "Keep independent Swift application phases together"
date: 2026-12-03
---

Native Swift-only application builds now declare object compilation before
independent module emission, so preparing the compiler's output map does not
hold compilation behind module emission. Compiler flags, retained debug objects
and resource reservations are unchanged. Mixed-language targets still emit their
Swift compatibility header before compiling sources that consume it.
