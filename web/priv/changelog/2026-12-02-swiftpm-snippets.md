---
title: SwiftPM snippet discovery
date: 2026-12-02
---

Struo now builds single-file executables from the root Swift package's
`Snippets/` directory without extra configuration. Snippets can import the
package's exported libraries and use its enabled traits. Declared products
still take precedence when a snippet has the same name.
