---
title: Ordered YAML entries and XXH3 hashes in project modules
date: 2026-12-02
---

Project modules can use `yaml_decode(src, mapping_entries = True)` to retain
root mapping order as a list of key-value pairs. Default YAML decoding and
nested values are unchanged.

`content_digest` now supports unseeded `xxh3_64` hashes, including unsigned
decimal output for format compatibility. XXH3 is noncryptographic and must
not authenticate content. Both operations run without invoking host tools.
