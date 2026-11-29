---
name: head-start
description: Runs reproducible Struo benchmarks against native builds or baseline Struo binaries, including warm edits, shared-cache network profiles and graph invalidation. Use when asked to benchmark Struo, add or rerun a Head Start project, structure benchmark evidence, or make a benchmark social card or post.
---

# Head Start

Head Start is a benchmark series with a fixed method and format, so every
project is measured and shown the same way.

1. Read `benchmarks/head-start/README.md` for experiment selection, the evidence contract and report format, then `benchmarks/head-start/AGENTS.md` for the adapter and shared-cache method. Choose the runner that answers the requested question; warm local edits, shared-cache restores and compiler diagnostics are different experiments.
2. Reuse or add `benchmarks/head-start/<project>/project.sh`. Smoke-test, then measure on an idle host. Retain a new run directory and report its provenance, correctness checks, wins, losses and limitations. Follow the README's sample-count and p95 rules. Use published releases for marketing comparisons; label unreleased optimization measurements unpublished.
3. Only when a card or social post is requested, read `socials/head-start/AGENTS.md`, render from the exact retained run, inspect the video and still, and draft the X and LinkedIn posts. Show Pedro the media and drafts for approval before publishing.

When the project needs something the harness lacks, such as a new native tool
timeline format, extend the generic scripts rather than forking them per
project.
