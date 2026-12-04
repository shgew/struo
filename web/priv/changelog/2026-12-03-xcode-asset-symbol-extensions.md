---
title: "Match native Xcode asset symbol extensions"
date: 2026-12-03
---

Native Xcode applications now honor
`ASSETCATALOG_COMPILER_GENERATE_SWIFT_ASSET_SYMBOL_EXTENSIONS`, including the
disabled default for absent or empty settings. Generated Swift asset symbols
therefore avoid framework extensions and imports that native Xcode does not
generate. Handwritten Apple applications keep the asset compiler's default
unless `asset_symbol_extensions` is explicitly set.
