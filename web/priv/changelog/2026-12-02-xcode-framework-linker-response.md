---
title: Build Swift frameworks with Xcode linker response files
date: 2026-12-02
---

Struo now reads workspace response files in `OTHER_LDFLAGS` when building
Swift-only Xcode frameworks. Edits to those files invalidate the link, and
Swift header output flags still cannot override the framework's generated header.
