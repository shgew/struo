# Summary grouping correction

The initial `analyze.py` expected one help checksum across all 61 primary builds. It failed after `verify.py` passed because help includes the version's source commit. There are five fixture commits and five help checksums. `checksums.json` retains the independently computed checksum set for each case; each has exactly one value across tools and repeats.

The retained `analyze.py` is the original failed summarizer. The top-level corrected summarizer groups help checks by case, preserving byte-for-byte comparisons between equivalent source commits. No build, sample, failed timing or outlier was replaced. The corrected summarizer also verifies the six separate memo-ablation builds and writes `comparison-summary.json` without replacing `verify.py`'s `summary.json`.
