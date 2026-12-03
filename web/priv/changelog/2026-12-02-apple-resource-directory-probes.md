---
title: Faster analysis for Apple projects with many resources
date: 2026-12-02
---

Struo now checks resource directories directly instead of starting a separate process for each path. This speeds up fresh analysis and validation of saved build plans without changing how resources or symbolic links are classified.

On macOS and Linux, Struo also restores cached file outputs when a resource changes from a file to a directory and back.
