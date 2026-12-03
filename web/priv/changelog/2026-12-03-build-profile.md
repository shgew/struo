---
title: Export a build timeline
date: 2026-12-03
---

Run `struo build TARGET --profile trace.json` to save a Chrome Trace Event timeline. Open it in Perfetto to see where the build spent time, when actions ran or restored cached outputs, and which actions depended on one another. Builds do not write a profile unless you request one.
