---
title: Presence-aware environment reads in graph modules
date: 2026-11-29
---

Graph modules can distinguish an unset environment variable from an explicitly
empty value with `host_env(name, preserve_absence = True)`. An unset variable
returns `None`; an empty variable returns `""`. The default call remains
backward-compatible and returns `""` for either case.

Both forms retain presence-aware observations for graph revalidation. This
does not authorize source publication or certify an executable declaration's
complete environment.
