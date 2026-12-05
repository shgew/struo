#!/usr/bin/env python3
"""Count completed clone calls by flags and captured creation stack."""
from collections import Counter
import json
from pathlib import Path
import re
import sys

path = Path(sys.argv[1])
blocks = []
for line in path.read_text().splitlines():
    if line.startswith(' > ') and blocks:
        blocks[-1][1].append(line)
    else:
        blocks.append((line, []))
pending = {}
counts = Counter()
for header, frames in blocks:
    call = re.match(r'^(\d+) (?:clone3?\(|<\.\.\. clone3? resumed>)', header)
    if not call:
        continue
    pid = call[1]
    if 'resumed>' in header:
        old_header, old_frames = pending.pop(pid)
        header = old_header + header
        frames = old_frames + frames
    if '<unfinished ...>' in header and 'resumed>' not in header:
        pending[pid] = (header, frames)
        continue
    if not re.search(r'= \d+\s*$', header):
        counts['failed'] += 1
        continue
    if 'CLONE_THREAD' not in header:
        counts['processes'] += 1
    elif any('stop_and_replace_ticker' in frame for frame in frames):
        counts['ticker_threads'] += 1
    elif any('tokio::runtime::blocking' in frame for frame in frames):
        counts['tokio_threads'] += 1
    else:
        counts['other_threads'] += 1
assert not pending
print(json.dumps(dict(counts), indent=2))
