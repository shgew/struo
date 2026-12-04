---
title: "Preserve native Xcode C compiler defaults"
date: 2026-12-03
---

C-family sources in native Xcode projects now use Xcode's default size
optimization and DWARF settings. Explicitly empty optimization settings keep
native Clang's bare `-O` behavior, while disabled debug information suppresses
DWARF. Authored compiler flags retain their precedence over these defaults.
Clang-linked apps and command-line tools also preserve the native link
optimization setting without passing compiler-only flags to the linker.
