---
title: Affected tests for deleted Turborepo inputs
date: 2026-12-02
---

`struo query affected-tests` now selects downstream tests when an explicit
Turborepo task input outside the package is deleted. Negated input patterns
and generated outputs do not count as explicit inputs for selection.
