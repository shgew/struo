---
title: HTTP cache uploads work under a WebDAV key prefix
date: 2026-12-13
---

An HTTP cache with a `key_prefix` on a WebDAV server no longer drops every
upload. Struo creates the prefix's folders the first time the server reports
them missing, then publishes the result. A server that still refuses the path
now produces a warning instead of a silent success.
