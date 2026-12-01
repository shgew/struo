---
title: Schedule Node.js test files with Struo
date: 2026-11-30
---

Declare a [`node_test`](/docs/reference/prelude/node_test) target for each file that uses Node's built-in test runner. Struo can select and schedule those files independently, including TypeScript files that use `tsx`, and preserves Node's native TAP report for case details.
