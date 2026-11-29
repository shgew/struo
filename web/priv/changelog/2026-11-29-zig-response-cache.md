---
title: Recheck Zig builds that use response files
date: 2026-11-29
---

Zig compilation and C header translation with response-file arguments now
bypass Struo's cache. Changing those files can no longer restore an old output
instead of passing the new options to the compiler.
