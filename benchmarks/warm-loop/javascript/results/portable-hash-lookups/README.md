# Portable discovery hash lookups

The unpublished optimized comparison uses `27fc5acc62075e624a6c910accce0e7c4a95fc33` with and without the archived `shipping.patch`. Both builds used `CARGO_PROFILE_RELEASE_DEBUG=0 mise exec -- cargo build --locked --release -p struo-cli -j 6`. The candidate changes the two per-target membership tables, not the sorted traversal, filesystem checks, or encoding. Nothing is shared across observations.

| Scenario | Baseline | Candidate | Native | Paired delta | Losses vs baseline / native |
| --- | ---: | ---: | ---: | ---: | ---: |
| Jest edit | 856.1 / 871.5 | 824.9 / 832.3 | 182.7 / 187.1 | −30.9 | 0 / 20 |
| Jest unchanged | 624.8 / 630.6 | 592.7 / 598.1 | 182.7 / 185.5 | −32.8 | 0 / 20 |
| Vitest edit | 840.3 / 848.3 | 809.6 / 822.3 | 232.2 / 235.8 | −28.5 | 0 / 20 |
| Vitest unchanged | 593.0 / 603.2 | 563.5 / 567.8 | 229.3 / 233.4 | −28.7 | 0 / 20 |

Times are median / exploratory nearest-rank p95 in milliseconds, with 20 rounds per scenario and a 64-case pinned fixture. The paired delta is the median of candidate minus baseline. `run.mjs … 20 --cli-only` verifies both reports, identical adapters, and the expected Struo misses and hits. Native does not create the portable manifests and still reruns all test cases on unchanged input.

The separate 15-pair traced Jest experiment measured portable hashing at 157.1 → 125.0 ms (−32.0 ms paired; no losses) and whole-command wall time at 627.7 → 596.6 ms (−30.5 ms paired; no losses). All fingerprints matched byte for byte, including the seed. Dependency expansion stayed at about 126 ms and live runner probes at about 143 ms. Each of the two existing portable observations still computed successfully and withheld the binding when a real Jest test changed an installed file's permissions or added a matched dependency. A test-first characterization also checked alias labels and the mode-sensitive digest encoding. No cross-phase reuse or parallel workers were added. This fixture does not measure peak memory on unusually large or heavily symlinked installations.

[Raw archive](raw.tar.gz): optimized binary hashes, host and toolchain pins, source patches, the phase harness, trace logs, ordered command output and samples (including losses), mutation repro, and validation logs. The performance results describe the pinned candidate, not the rebased shipping head.
