---
title: Xcode bundle development language
date: 2026-12-02
---

Struo uses the Xcode project's development region in authored and generated app
Info.plists. An explicit `DEVELOPMENT_LANGUAGE` build setting, including one in
an xcconfig file, takes precedence over the project default. Project and target
xcconfigs can also retain the lower-level value with `$(inherited)`.
