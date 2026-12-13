# rust-analyzer, published Struo v3.1.1, warm local incremental edits (2026-12-12)

Companion run to [`../2026-12-12-v3.1.1-same-region/`](../2026-12-12-v3.1.1-same-region/), measuring all 7 incremental-capable tool configurations on the same idle 16-CPU Linux orb (`rustc 1.100.1`, `rust-analyzer` commit `271bcc0ad9d89541511fbd9288e8a613b53bafc5`, official GitHub Release `struo 3.1.1`).

- **Correctness**: 67 of 67 builds passed binary validation with identical `rust-analyzer parse` output SHA-256 (`86af4a7679ae53b4c6a775c0da7ac973e516991a6bd883273fdf69dea5398f16`), 0 parse failures.

## Results (medians of 5 rounds)

| Scenario | `subrosa` | `cargo` | `struo-stateful` | `buck2` | `sccache` | `struo` | `bazel` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `incremental-leaf` (`crates/rust-analyzer/src/lib.rs`) | **2.26s** | 2.42s | 3.23s | 6.33s | 6.34s | 6.75s | 9.45s |
| `incremental-core` (`crates/stdx/src/lib.rs`) | omitted* | **8.62s** | 10.69s | omitted* | 28.12s | 27.59s | 36.99s |

\* `buck2` and `subrosa` ran leaf edits only here so their incremental caches stayed within the orb's free-disk budget (~6.8 GiB free on `/dev/vda`; `subrosa` previously hit `SR5020` on core edit 9 in `2026-12-12-v3.1.1-same-region`).

## Takeaways

- Warm local edits with `rustc` incremental compilation enabled remain fastest in `subrosa` (`2.26s`) and `cargo` (`2.42s`) on leaf edits, and `cargo` (`8.62s`) on core edits.
- Enabling Struo's opt-in `struo-stateful` mode cuts Struo's local edit time from `6.75s` to `3.23s` on leaf edits (2.1x faster) and from `27.59s` to `10.69s` on core edits (2.6x faster), landing within ~0.8s (leaf) and ~2.1s (core) of `cargo`, while stateless `struo` (`6.75s` / `27.59s`) sits alongside `buck2` (`6.33s`) and `sccache` (`6.34s` / `28.12s`) and ahead of `bazel` (`9.45s` / `36.99s`).
