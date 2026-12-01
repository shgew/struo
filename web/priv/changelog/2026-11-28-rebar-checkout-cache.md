---
title: Rebar bytecode keeps source paths from the current checkout
date: 2026-11-28
---

Struo no longer reuses Rebar compilation results across checkout paths.
Erlang bytecode can record absolute source paths, so a shared cache could
restore bytecode whose compile metadata pointed into a different checkout.
Configuration produced by `rebar.config.script` is also cached per checkout,
since the script can include absolute paths. Repeat builds in the same
checkout can still reuse cached results.
