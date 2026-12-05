"""Repeat the interrupted candidate with a fresh edit namespace and destination."""
import hashlib
import importlib.util
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("runner", HERE / "run.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)
assert runner.PHASE == "candidate"
runner.OUT = HERE / "candidate-rerun"
runner.driver.OUT = runner.OUT
runner.PREFIX = "post-replay-rerun-20261204-candidate"
runner.main()
path = runner.OUT / "meta.json"
meta = json.loads(path.read_text())
meta["launcher_file"] = "rerun.py"
meta["launcher_sha256"] = hashlib.sha256(Path(__file__).read_bytes()).hexdigest()
runner.driver.save_json(path, meta)
