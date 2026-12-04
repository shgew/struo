---
title: Preserve pnpm script policy in staged builds
date: 2026-12-02
---

Struo now includes root `pnpm-workspace.yaml` and credential-free `.npmrc`
configuration in staged pnpm builds. Native script runners retain configuration
precedence, including prebuild and postbuild policy. Changing that configuration
invalidates cached builds.

Configuration files must be regular files inside the package. Authentication
tokens and credential-bearing URLs are rejected before staging because build
inputs can enter shared caches. Malformed nonempty active registry and proxy
URLs report a redacted error, even when a native package manager retains the
raw value. Credential checks in comments are best effort, not a guarantee
against arbitrary or escaped secrets.
