---
title: Faster graph and analysis cache reuse
date: 2026-12-05
---

Struo reuses validated analysis when a checkout is recreated at the same canonical path. Analysis records stay in the configured local cache and remain private to that machine. Identical executable reinstalls can reuse them; changed executables and changed observed inputs invalidate them.

Deferred graph updates validate the changed declarations while preserving cycle, visibility and dependency checks. Compact graph records and shared scheduler labels reduce repeated serialization and copying. Verified directory snapshots avoid redundant restoration, and dependency discovery batches already-active metadata requests.

Non-interactive builds no longer create background spinner threads for a hidden progress panel. Completion output remains available.

These changes do not make analysis records portable between different checkout paths or upload them to a remote cache.
