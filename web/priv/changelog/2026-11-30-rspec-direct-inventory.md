---
title: RSpec can discover examples directly in the workspace
date: 2026-11-30
---

On Unix, set `direct_inventory = true` on an `rspec_test` target to collect
examples from the original workspace without launching the Ruby adapter for
discovery. Exact test execution and coverage collection are unchanged. Leave
the option off if the runner needs setup from the configured Ruby launcher.
