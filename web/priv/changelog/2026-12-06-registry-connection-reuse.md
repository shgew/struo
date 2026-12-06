---
title: Reuse connections for registry requests and source downloads
date: 2026-12-06
---

Every `fetch_response` and `download` action used to create its own HTTP
client. Each request therefore loaded the system's certificate roots and
opened a new TLS connection, even when hundreds of requests went to the same
host in the same build.

Requests now share one client per kind for the whole build, so connections
are pooled and HTTP/2 hosts serve many requests over one connection. Building
Helix with empty caches, the median registry index request went from 34 to 9
milliseconds and the median crate download from 41 to 17. Responses,
redirects, integrity checks and cache keys are unchanged. This applies to
every toolchain that fetches metadata or sources.
