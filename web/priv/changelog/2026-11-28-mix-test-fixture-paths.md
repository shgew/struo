---
title: Native Mix tests can find project fixtures from the compiled app
date: 2026-11-28
---

Native Mix tests now run with their compiled application at the same directory
depth as `mix test`. Tests such as Phoenix's endpoint tests can find fixtures
relative to the application directory without a `struo.toml` or changes to the
developer's `_build`.
