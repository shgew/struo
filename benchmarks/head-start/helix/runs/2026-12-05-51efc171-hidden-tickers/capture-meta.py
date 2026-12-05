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
    system=platform.uname()._asdict(), cpu=command('lscpu'),
    memory=Path('/proc/meminfo').read_text(),
    memory_limit={str(path): path.read_text().strip() for path in
                  [Path('/sys/fs/cgroup/memory.max'), Path('/sys/fs/cgroup/memory/memory.limit_in_bytes')]
                  if path.exists()},
    toolchain=command('/home/user/.cargo/bin/rustc', '+1.100.1', '-Vv'),
    cargo=command('/home/user/.cargo/bin/cargo', '+1.100.1', '-V'),
    fixture=command('git', '-C', '/home/user/fresh-cache-bench/source', 'show-ref', '--heads'),
    binaries={name: digest('/home/user/fresh-cache-bench/' + name) for name in
              ['struo-memo-51efc171', 'struo-hidden-tickers-51efc171']},
    mbx_sha256=digest('/dev/shm/fresh-cache-bench/mbx-bin/mbx'),
    reused_baseline_seed_sha256=digest('/dev/shm/helix-hidden-tickers/before/struo.tar.zst'),
    seed_provenance='The exact baseline archive is reused from the descriptor experiment before seed (25.313-second prime). Every consumer independently unpacks it; no previous checkout outputs survive. Candidate and mbx seeds are newly created in this run.',
    build_command='CARGO_TARGET_DIR=/home/user/struo-footprints-target mise exec -- cargo build --locked --release -p struo-cli --bin struo -j2',
    scope='Default non-quiet fresh-consumer builds with local cache archives, offline prefetched dependencies, native incremental defaults and OS caches unflushed. CPU/thread captures and quiet ablation are separate from timing. See inputs/run.py for exact commands and environment.',
    excluded='Main advanced during compilation with jsonwebtoken 10 to 12 and lockfile changes. Both measured Struo binaries remain on 51efc171 plus the recorded candidate patches. No other thread validation/scheduler changes, new warm-local, cold-clean, cloud-cache or memory claims.',
)
(HERE / 'meta.json').write_text(json.dumps(meta, indent=2) + '\n')
