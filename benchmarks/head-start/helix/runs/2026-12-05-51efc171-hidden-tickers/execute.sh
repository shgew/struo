#!/bin/sh
set -eu
HERE=$(dirname "$(realpath "$0")")
test ! -d "$HERE/before"
test ! -d "$HERE/after"
test -f /dev/shm/helix-hidden-tickers/before/struo.tar.zst
python3 "$HERE/diagnose.py" after seed
python3 "$HERE/diagnose.py" after seed-mbx
for variant in before after; do
    python3 "$HERE/diagnose.py" "$variant" cpu
    python3 "$HERE/diagnose.py" "$variant" threads
done
for n in 1 2 3 4 5; do
    for case in no-change commit-term commit-core; do
        if test $((n % 2)) = 1; then
            python3 "$HERE/diagnose.py" before observe "$case" "$n"
            python3 "$HERE/diagnose.py" after observe "$case" "$n"
            python3 "$HERE/diagnose.py" after observe-mbx "$case" "$n"
        else
            python3 "$HERE/diagnose.py" after observe-mbx "$case" "$n"
            python3 "$HERE/diagnose.py" after observe "$case" "$n"
            python3 "$HERE/diagnose.py" before observe "$case" "$n"
        fi
    done
done
for case in semantic semantic-revert; do
    python3 "$HERE/diagnose.py" after observe-cargo "$case" 0
    python3 "$HERE/diagnose.py" after observe "$case" 0
    python3 "$HERE/diagnose.py" after observe-mbx "$case" 0
done
