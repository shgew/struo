#!/usr/bin/env bash
set -euo pipefail
out=$(dirname "$(realpath "$0")")
profiles=/home/user/helix-benchmark-state/compact-leaf-profiles
perf=/usr/lib/linux-tools-6.8.0-151/perf
"$perf" script --ns -F pid,time,event -i "$profiles/preflight.data" > "$out/preflight-events.txt" 2> "$out/preflight-export.stderr"
for data in "$profiles"/leaf-*.data; do
  stem=$(basename "$data" .data)
  "$perf" script --ns -F comm,pid,tid,time,event,ip,sym,dso -i "$data" \
    2>"$out/$stem-export.stderr" | c++filt -s rust | gzip -c >"$out/$stem-stacks.txt.gz"
  "$perf" report --stdio --no-children --percent-limit 0 -i "$data" \
    2>"$out/$stem-self.stderr" | c++filt -s rust >"$out/$stem-self.txt"
  "$perf" report --stdio --children --percent-limit 0 -i "$data" \
    2>"$out/$stem-inclusive.stderr" | c++filt -s rust >"$out/$stem-inclusive.txt"
done
