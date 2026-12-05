#!/bin/sh
set -eu
export PYTHONDONTWRITEBYTECODE=1
HERE=$(dirname "$(realpath "$0")")
test ! -d "$HERE/before"
test ! -d "$HERE/after"
python3 "$HERE/measure.py" before seed struo
python3 "$HERE/measure.py" after seed struo
python3 "$HERE/measure.py" after seed mbx
for n in 1 2 3 4 5; do
    for case in no-change commit-term commit-core; do
        if test $((n % 2)) = 1; then
            python3 "$HERE/measure.py" before observe struo "$case" "$n"
            python3 "$HERE/measure.py" after observe struo "$case" "$n"
            python3 "$HERE/measure.py" after observe mbx "$case" "$n"
        else
            python3 "$HERE/measure.py" after observe mbx "$case" "$n"
            python3 "$HERE/measure.py" after observe struo "$case" "$n"
            python3 "$HERE/measure.py" before observe struo "$case" "$n"
        fi
    done
done
for case in semantic semantic-revert; do
    python3 "$HERE/measure.py" after observe cargo "$case" 0
    python3 "$HERE/measure.py" after observe struo "$case" 0
    python3 "$HERE/measure.py" after observe mbx "$case" 0
done
