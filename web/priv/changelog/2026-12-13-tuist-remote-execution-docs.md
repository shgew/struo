---
title: Infrastructure documentation covers verified providers
date: 2026-12-13
---

The documentation now covers Tuist as the remote execution provider. Guides for
the sandbox execution providers have been removed, and their old addresses lead
to Tuist's worker setup.

The shared cache guides now list only providers verified to restore one
machine's results on another: Tuist, HTTP caches such as `struo cache serve`
and WebDAV servers, and object storage on S3, Azure, or a shared directory.
The Sprites cache and Google Cloud Storage are no longer documented.
