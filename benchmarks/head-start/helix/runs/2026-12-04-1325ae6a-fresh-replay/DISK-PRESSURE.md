# Disk-constrained attempt

All 70 builds succeeded, including the semantic change and revert controls.
The trace/output verifier passed. However, mbx's default free-space collector
evicted shared cache objects during this run because the cache disk had less
than its 5 GiB threshold. The raw logs retain those events, including 327
action results evicted in the second leaf-edit round. Its default 2 GiB
store-reserve threshold also exceeds the free space in several observations.

Keep these results as evidence of this restricted environment, not as an
unrestricted fresh-cache comparison. The candidate, baseline, samples,
outliers, raw logs and input hashes remain unchanged. The separately retained
`2026-12-04-1325ae6a-fresh-replay-headroom` rerun keeps the same binaries,
compiler settings and measurement paths, restores independent new seeds and
provides disk headroom without changing either tool's cache policy.
