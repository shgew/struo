# Interrupted headroom pilot

The pilot retained 38 successful builds, including a complete first main
round and semantic change/revert controls. During the first core-edit mbx
build, its background collector reported 4.8 GiB free, below this disk's
5 GiB default threshold. No cache-policy override applied. This pilot does
not support the intended unrestricted comparison.

After detecting the pressure message, the seed directory was renamed outside
the active cache. The current observation completed, then the driver stopped
at the next snapshot-copy prerequisite before starting another timed build.
The nonzero execution status and copy failure remain in `execution.log`.
No completed observation or frozen input was replaced. The separately retained
`fresh-replay-final` attempt supplies additional disk headroom and new seeds.
