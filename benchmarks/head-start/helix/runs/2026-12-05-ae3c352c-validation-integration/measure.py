#!/usr/bin/env python3
import hashlib
import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('bench', HERE / 'inputs/run.py')
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)
variant, mode = sys.argv[1:3]
assert variant in ('before', 'after')
bench.HERE = HERE / variant
bench.HERE.mkdir(exist_ok=True)
bench.SEEDS = Path('/dev/shm/helix-validation-integration') / variant
bench.STRUO = str(bench.ROOT / ('struo-hidden-tickers-51efc171' if variant == 'before'
                              else 'struo-integrated-ae3c352c'))
pins = {name: hashlib.file_digest(Path(path).open('rb'), 'sha256').hexdigest()
        for name, path in [('struo', bench.STRUO), ('mbx', bench.MBX)]}
pinfile = bench.HERE / 'pins.json'
if pinfile.exists():
    assert json.loads(pinfile.read_text()) == pins
else:
    pinfile.write_text(json.dumps(pins, indent=2) + '\n')
if mode == 'seed':
    bench.seed(sys.argv[3])
elif mode == 'observe':
    bench.observe(sys.argv[3], sys.argv[4], int(sys.argv[5]))
else:
    raise ValueError(mode)
