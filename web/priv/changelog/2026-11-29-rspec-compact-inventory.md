---
title: RSpec can collect a compact test inventory
date: 2026-11-29
---

Set `compact_inventory = true` on an `rspec_test` target to collect only example
IDs during discovery with an RSpec 3 runner that supports custom formatters.
Struo still uses RSpec's native dry run and filters. Normal test execution and
targets that do not opt in keep the standard RSpec report.
