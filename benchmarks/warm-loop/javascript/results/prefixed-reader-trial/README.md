# Rejected prefixed-reader trial

An unchanged 64-case Jest run on `74a9f73b51c7495c95042c98640c03c96a9fb889` measured 123.0 ms for two independent portable input hashes, 107.0 ms for four dependency expansions, and 140.0 ms for live tool commands (15 traced A/A pairs, baseline-side medians). Do not add these three inclusive phases to other events that may overlap them. Both sides used the same previously built binary: the source delta from its pinned build to `74a9f73b` outside the shipped prefilter is benchmark-only. Runner probes were left alone.

The unpublished candidate builds that revision with the archived patch: hash the first 8 KiB using a small buffer, then delegate to BLAKE3's regular 64 KiB reader loop if the file is larger. The separate 15-pair candidate run measured 136.1 → 137.0 ms for hashing (+0.7 ms paired, 12 losses) and 668.6 → 677.5 ms for wall time (+6.3 ms paired, 11 losses). All portable fingerprints matched. The A/A and A/B blocks are separate; compare within blocks only.

| Scenario | Baseline | Candidate | Native | Candidate minus baseline, paired | Losses vs baseline / native |
| --- | ---: | ---: | ---: | ---: | ---: |
| Jest edit | 904.6 / 988.0 | 902.1 / 932.0 | 195.2 / 208.0 | −2.7 | 8 / 20 |
| Jest unchanged | 664.2 / 713.0 | 658.1 / 703.5 | 194.8 / 206.6 | −3.0 | 9 / 20 |
| Vitest edit | 904.3 / 928.1 | 895.8 / 950.7 | 256.2 / 267.4 | −0.9 | 10 / 20 |
| Vitest unchanged | 624.0 / 640.4 | 626.4 / 653.7 | 257.4 / 268.9 | +5.5 | 12 / 20 |

Times are median / exploratory nearest-rank p95 in milliseconds, with 20 rounds per scenario. Jest 30.5.2 and Vitest 4.1.11 are pinned through the npm lockfile. The CLI harness checks 64 native and normalized case results, adapter equality, and expected edit misses and unchanged hits. Native reruns cases and does not create portable manifests. These results do not establish a reliable end-to-end win or production tail latency.

Six digest tests passed before and after the trial, including contiguous byte equivalence across the threshold with interrupted and positive short reads. Adversarial review found an extra data read for stable files between 8 and 64 KiB, two buffer initializations in that path, and changed BLAKE3 chunk batching. It also identified missing partial-read terminal-error coverage. The patch was rejected rather than adding a size policy without measured benefit. No production or test source changes shipped from this trial.

[Raw evidence](raw.tar.gz) includes both phase series, ordered whole-command samples and outputs, exact patch, toolchain and binary pins, harnesses, and test logs. The candidate used `CARGO_PROFILE_RELEASE_DEBUG=0 mise exec -- cargo build --locked --release -p struo-cli -j 6`; the whole-command comparison used `run.mjs … 20 --cli-only`.
