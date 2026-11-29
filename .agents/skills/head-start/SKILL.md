---
name: head-start
description: Runs a Head Start benchmark, Struo's series comparing a popular open source project's native build with Struo from fresh checkouts with a shared cache, over simulated network latencies and with commit-history invalidation, then makes its animated social card and posts for X and LinkedIn. Use when asked to benchmark Struo on an open source project, add a project to Head Start, rerun one, or make a benchmark card or post.
---

# Head Start

Head Start is a benchmark series with a fixed method and format, so every
project is measured and shown the same way.

1. Read `benchmarks/head-start/AGENTS.md` and follow it: add
   `benchmarks/head-start/<project>/project.sh`, smoke-test, then run
   `benchmarks/head-start/run.sh <project>` against a published Struo release
   on an idle machine. Commit `<project>/results/` and a `<project>/README.md`
   that states what Struo wins and where it doesn't.
2. Read `socials/head-start/AGENTS.md` and follow it: add
   `socials/head-start/<project>.json`, render the video, watch it, and draft
   the X and LinkedIn posts.
3. Show Pedro the video, the still and both posts, and wait for his approval.
   Nothing is posted without it.

When the project needs something the harness lacks, such as a new native tool
timeline format, extend the generic scripts rather than forking them per
project.
