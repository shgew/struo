#!/usr/bin/env python3
import datetime
import hashlib
import json
import platform
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
def command(*argv):
    return subprocess.check_output(argv, text=True).strip()

def digest(path):
    with Path(path).open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()

meta = dict(
    date_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
    base_revision=command('git', 'rev-parse', 'HEAD'),
    fetched_origin_main=command('git', 'rev-parse', 'origin/main'),
    excluded_main_diff=command('git', 'diff', '--stat', 'HEAD', 'origin/main'),
    source_patch_sha256=digest(HERE / 'inputs/candidate.patch'),
    system=platform.uname()._asdict(),
    cpu=command('lscpu'),
    affinity=command('taskset', '-pc', str(__import__('os').getpid())),
    memory=Path('/proc/meminfo').read_text(),
    memory_limit={str(path): path.read_text().strip() for path in
                  [Path('/sys/fs/cgroup/memory.max'), Path('/sys/fs/cgroup/memory/memory.limit_in_bytes')]
                  if path.exists()},
    toolchain=command('/home/user/.cargo/bin/rustc', '+1.100.1', '-Vv'),
    cargo=command('/home/user/.cargo/bin/cargo', '+1.100.1', '-V'),
    fixture=command('git', '-C', '/home/user/fresh-cache-bench/source', 'show-ref', '--heads'),
    binaries={name: digest('/home/user/fresh-cache-bench/' + name) for name in
              ['struo-memo-51efc171', 'struo-fd-footprints-51efc171']},
    mbx_sha256=digest('/dev/shm/fresh-cache-bench/mbx-bin/mbx'),
    build_command='CARGO_TARGET_DIR=/home/user/struo-footprints-target mise exec -- cargo build --locked --release -p struo-cli --bin struo -j2',
    scope='Unpublished descriptor-path candidate vs memo candidate and released mbx 2.0.0. Fresh same-path local-cache consumers; zstd archive unpack is separately timed. No network shaping, no OS-cache flushing, dependencies prefetched, no managed local execution-state option. See inputs/run.py for exact environment and commands.',
    baseline_inputs='inputs/meta.json and inputs/source.patch are historical baseline provenance only, not current run metadata. Product base and full candidate patch above identify the tested candidate. No other thread patch is imported.',
)
(HERE / 'meta.json').write_text(json.dumps(meta, indent=2) + '\n')
