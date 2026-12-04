---
title: "Debug Swift apps from native Xcode projects"
date: 2026-12-01
---

Swift apps and app extensions built from Xcode projects now emit DWARF by
default, so LLDB can resolve source breakpoints without a dSYM. An explicitly
empty debug format or disabled debug symbols turns off automatic Swift DWARF.
When enabled, native Xcode targets apply DWARF after authored debug flags,
including flags in response files, matching Xcode even after `-gnone`.
Handwritten Apple targets retain authored debug-flag precedence.

Native Xcode targets also preserve Swift's native optimization default: an
absent `SWIFT_OPTIMIZATION_LEVEL` selects `-O`, while an explicitly empty value
emits no optimization flag. Explicit optimization settings remain unchanged.
Authored optimization flags in `OTHER_SWIFT_FLAGS` follow these defaults and
retain Xcode's effective precedence.
