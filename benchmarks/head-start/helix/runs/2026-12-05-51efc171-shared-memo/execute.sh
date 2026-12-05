#!/bin/sh
# Retained driver, executed as two shell calls after compatibility controls.
set -eu
RUN=benchmarks/head-start/helix/runs/2026-12-05-51efc171-shared-memo
/usr/bin/python3 "$RUN/run.py" seed mbx
/usr/bin/python3 "$RUN/run.py" seed baseline
/usr/bin/python3 "$RUN/run.py" seed struo
for tool in cargo baseline struo mbx; do
  /usr/bin/python3 "$RUN/run.py" observe "$tool" semantic 99
  /usr/bin/python3 "$RUN/run.py" observe "$tool" semantic-revert 99
done
for n in 1 2 3 4 5; do /usr/bin/python3 "$RUN/run.py" round "$n"; done
/usr/bin/python3 "$RUN/ablate.py"
/usr/bin/python3 "$RUN/verify.py"
/usr/bin/python3 "$RUN/analyze.py"
