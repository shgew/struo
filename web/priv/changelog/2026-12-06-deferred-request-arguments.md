---
title: Carry deferred graph arguments without copying them
date: 2026-12-06
---

A resolver that continues in rounds passes its state to the next round
through `defer_graph(args = ...)`. Struo copied that state five times for
every request: out of Starlark, into a typed record, back to JSON, back into
Starlark, and out again when the callback returned. A Cargo workspace declares
one request per member, each carrying the whole selection, so the first build
of Helix spent about a quarter of a second of single-threaded time on these
copies before any source download could start.

`defer_graph` now converts `args` once. When the callback returns a request
whose arguments are unchanged, Struo keeps that conversion instead of reading
the arguments back, and requests share their arguments from then on. A
callback also receives its inputs without a copy of them being made first, and
recording a finished round for later builds no longer delays the round's own
targets.

Module authors do not need to change anything. `defer_graph` still returns a
dictionary, and a request edited before it is returned is used as edited.
