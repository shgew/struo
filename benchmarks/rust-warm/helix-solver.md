# Helix Cargo solver work budget

Helix `1a3fdfda6dfdda4567af6093a6249bb2bb422fc6`, lockfile SHA-256 `53f4bb5a5f653dbaf8ed6fb5223e83e51b659e8fc6120bcba861e29a0aadf29b`. The checkout was prepared by `helix.py`, with managed local execution state capped at 2 GiB, pinned Rust 1.99.0, and a warm shared metadata cache. Command: `struo -C <checkout> --cpu-limit 2 --memory-limit 2GiB build cargo_helix_term_bin_hx --quiet`. The probe had a separate 4.5 GiB process-RSS guard and no wall cutoff.

## Exact failure

The uninstrumented selection result was exit 2 after 116.154 s, 187 completed metadata fetches, and no compiler actions, at 3,689,560 KiB peak sampled RSS. Session `01a22785-49b2-7414-a55c-5b0ea090cd48`, binary SHA-256 `a9c4bbd70502c40f8319f6f0985d375f99597f080a7ebb22ee1d3d0f55cce90a`. Its diagnostic printed the solver's `max_work=100000` default, not the budget supplied by the graph.

With debit counters added, session `01a22793-2862-7458-baf8-364e25ce922c` exited 2 after 137.738 s, 187 completed metadata fetches, and no compiler actions, at 3,491,708 KiB peak sampled RSS. Binary SHA-256 `390eb0f6fdb2b325d5dc369f5d5ee73b9805633994467938b94e82db42041add`; Struo base `ef4fa4ff770068a494d7de0f0cc5ef0f746b7193` plus the then-local deferred ownership correction, identity fast path, and temporary phase/debit probes. Neither process hit the RSS guard. These two wall times are different instrumentation builds, not a speed pair.

| Shared-budget debit | Work units |
| --- | ---: |
| Manifest adaptation | 380,783 |
| Solver setup, including lock path binding | 111,985 |
| Package-version indexing | 674,460 |
| Eager dependency preparation | 2,484,153 |
| Rust-version preference | 16,133 |
| Root requests | 1,244 |
| Lock retention | 43,735 |
| Per-edge retained-lock lookup | 10,751 |
| Candidate enumeration and matching | 55,855 |
| Activation including feature closure | 220,902 |

The budget started at 4,000,000, entered version selection at 3,619,217, and crossed zero by one unit while enumerating candidates. Before the failing debit, the solver indexed 9,471 records, prepared 36,544 dependency requests, and reached 633 requests without a backtrack. Eager dependency preparation accounted for 62.1% of all debits; the final candidate scan was not the dominant cost.

## Candidate and controlled replay

Registry observation already validates requirements for every accepted row. The candidate prepares dependency requests for a registry version only when the search first tries that version, reusing its prepared requests on subsequent visits within the same solve. Local and Git dependencies stay eager. No work limit, lock policy, candidate ordering, feature state, or registry admission check changes.

One paired replay used the same retained metadata responses and Helix lock, reconstructed workspace packages, 9,471 normalized records, and identical 4,000,000-unit ceilings. Both sides next requested `gix-validate`. This is a reconstructed solver snapshot, not an exact replay of the failing CLI continuation; its eager side had 4,263 units left and had traversed 678 requests.

| Same-input replay | Eager | On first try |
| --- | ---: | ---: |
| Manifest adaptation | 380,755 | 380,755 |
| Other selection debits | 1,130,790 | 1,130,790 |
| Dependency preparation | 2,484,192 | 59,107 |
| Work units remaining | 4,263 | 2,429,348 |

The first reduced test used one registry name with 250 historical versions, one retained older version, and a pinned leaf. It returned `limit` at 50,000 units before the change, then resolved the same pinned edge at the same budget. The retained regression goes through sparse row parsing and production graph selection at the unchanged 4,000,000-unit ceiling: the old graph exhausted work, while the candidate chose the four locked `1.37.0` versions and their shared leaf, and never admitted the malformed historical rows.

Cargo [registers selected previous lock nodes and edges](https://github.com/rust-lang/cargo/blob/5f94df4789f005f9a352888e8355ffc645b7ed0e/src/ops/resolve.rs#L775-L805) and its registry [parses full summaries only after version matching](https://github.com/rust-lang/cargo/blob/5f94df4789f005f9a352888e8355ffc645b7ed0e/src/sources/registry/index/mod.rs#L284-L339). rules_rust [reuses a pinned generation context and otherwise consumes Cargo metadata and its lock](https://github.com/bazelbuild/rules_rust/blob/5d40f133884051b9a823937884ec62aac3abfe79/crate_universe/src/cli/generate.rs#L129-L205). The Struo candidate does not invoke Cargo or skip fresh lock and registry input checks.

## Fresh candidate outcome

The release candidate used Struo `9c73e8a64a2d29568d82d27e86b07132c9498acc` (including the landed deferred-graph changes) plus the Starlark patch. Binary SHA-256 `a38a8020390cad22d4dbce98ada8ea333857269d79b89cb596702121ef8b12b4`, session `01a2279a-7495-744f-860f-7fd55bf03904`. The same command and guards reached 267 completed metadata fetches, passed selection, and exited 2 during compiler-environment lowering after 228.307 s. The failure was `attribute rustc_env expects type map<string, string>: entry CARGO_PKG_README: expected a string, got bool`. Peak sampled RSS was 4,399,920 KiB; the guard did not fire. No `rustc` action ran.

These measurements establish a reduction in solver work and progress beyond the previous failure, not a completed Helix build or a wall-time speedup. The fresh binary went farther and ran longer than the old failing binary; the commands did not perform the same work, so their wall times are not a speed pair. No new no-op, warm-leaf, or p95 result is available without a successful seed.
