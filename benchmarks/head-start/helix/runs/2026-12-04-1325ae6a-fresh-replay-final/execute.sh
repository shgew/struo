#!/usr/bin/env bash
set -euo pipefail
DIR=$(dirname "$(realpath "$0")")
for tool in mbx baseline struo; do
  python3 "$DIR/run.py" seed "$tool"
done
for scenario in no-change commit-term commit-core; do
  for tool in mbx baseline struo; do
    python3 "$DIR/run.py" observe "$tool" "$scenario" 0
  done
done
for scenario in semantic semantic-revert; do
  for tool in cargo mbx baseline struo; do
    python3 "$DIR/run.py" observe "$tool" "$scenario" 0
  done
done
for round in 1 2 3 4 5; do
  python3 "$DIR/run.py" round "$round"
done
python3 "$DIR/verify.py"
