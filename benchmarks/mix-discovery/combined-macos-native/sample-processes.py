#!/usr/bin/env python3
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import time

parser = argparse.ArgumentParser()
parser.add_argument('output', type=Path)
parser.add_argument('trial')
parser.add_argument('binary', type=Path)
parser.add_argument('args', nargs=argparse.REMAINDER)
options = parser.parse_args()
binary = options.binary.resolve(strict=True)
with binary.open('rb') as binary_file:
    digest = hashlib.file_digest(binary_file, 'sha256').hexdigest()
capture = options.output.open('x')
start = time.monotonic()
proc = subprocess.Popen([binary, *options.args])
descendants = {proc.pid}
spans = {}
while proc.poll() is None:
    sample = time.monotonic() - start
    output = subprocess.check_output(['/bin/ps', '-axww', '-o', 'pid=,ppid=,comm=,args='], text=True, errors='replace')
    rows = []
    for line in output.splitlines():
        match = re.match(r'^\s*(\d+)\s+(\d+)\s+(\S+)\s+(.*)', line)
        if match:
            rows.append((int(match[1]), int(match[2]), match[3], match[4]))
    while True:
        new = {pid for pid, parent, _, _ in rows if parent in descendants} - descendants
        if not new:
            break
        descendants.update(new)
    for pid, _, _, args in rows:
        if pid not in descendants or args.split(' ', 1)[0].rsplit('/', 1)[-1] not in {'beam.smp', 'beam.jit'}:
            continue
        if '--version' in args:
            phase = 'mix-version' if '/bin/mix ' in args else 'elixir-or-elixirc-version'
        elif 'mix_home = System.get_env' in args:
            phase = 'mix-home-hex'
        elif 'mix_project/compile.exs' in args:
            phase = 'compile'
        else:
            phase = 'other-beam'
        record = spans.setdefault(pid, {'phase': phase, 'first_s': sample, 'last_s': sample, 'samples': 0})
        record['last_s'] = sample
        record['samples'] += 1
    time.sleep(.015)
with capture:
    capture.write(json.dumps({'trial': options.trial, 'binary_sha256': digest, 'wall_s': time.monotonic() - start, 'status': proc.returncode, 'spans': sorted(spans.values(), key=lambda span: span['first_s'])}) + '\n')
sys.exit(proc.returncode)
