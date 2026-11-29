# Aborted final readiness measurement

This attempt is excluded from performance results. Its first Struo leaf build
failed the managed-state free-space guard: 393,945,088 bytes were available,
but outstanding growth and safety headroom required 558,345,748 bytes.

The seed, no-op timings, first Cargo leaf timing and failed Struo command's
timing/logs are retained for audit. The script stopped on the nonzero exit;
it did not produce a complete matrix or summary. Do not pool these samples
with a successful run.

Before rerunning, disposable older benchmark executables were removed,
debugging symbols were stripped from test executables, and release-library
build artifacts were moved to the orb's other volume with symlinks at their
original paths. The measured executable bytes did not change. Neither Cargo's
compiler state nor Struo's compiler state or cache was manually pruned.
Both tools are seeded again outside the measured cells. Struo's dirty-state
recovery may discard the interrupted action's state during that seed.
