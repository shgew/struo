"""Measure the pytest version probes and check whether they are equivalent."""

import importlib.metadata
import json
import platform
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path


PROBES = {
    "python_version": ["--version"],
    "pytest_import": ["-c", "import pytest; print(pytest.__version__)"],
    "pytest_metadata": ["-c", 'from importlib.metadata import version; print(version("pytest"))'],
}


def probe(name, cwd):
    return subprocess.run([sys.executable, *PROBES[name]], cwd=cwd, capture_output=True, text=True, check=False)


def main():
    version = importlib.metadata.version("pytest")
    samples = {name: [] for name in PROBES}
    controls = {}
    with tempfile.TemporaryDirectory(prefix="struo-pytest-probes-") as temporary:
        root = Path(temporary)
        order = list(PROBES)
        for _ in range(20):
            for name in order:
                start = time.perf_counter_ns()
                result = probe(name, root)
                samples[name].append((time.perf_counter_ns() - start) / 1e6)
                assert result.returncode == 0, result.stderr
                if name != "python_version":
                    assert result.stdout.strip() == version, result.stdout
            order.append(order.pop(0))
        for label, source in [
            ("shadowed", '__version__ = "workspace-shadow-test"\n'),
            ("broken_import", 'raise RuntimeError("broken workspace import")\n'),
        ]:
            fixture = root / label
            fixture.mkdir()
            (fixture / "pytest.py").write_text(source, encoding="utf-8")
            controls[label] = {}
            for name in ("pytest_import", "pytest_metadata"):
                result = probe(name, fixture)
                controls[label][name] = {"code": result.returncode, "stdout": result.stdout.strip(), "stderr": result.stderr.strip().replace(str(root), "<fixture>")}
            assert controls[label]["pytest_metadata"]["stdout"] == version
        assert controls["shadowed"]["pytest_import"]["stdout"] == "workspace-shadow-test"
        assert controls["broken_import"]["pytest_import"]["code"] != 0
        assert controls["broken_import"]["pytest_metadata"]["code"] == 0
    print(json.dumps({
        "python": sys.version,
        "pytest": version,
        "platform": platform.platform(),
        "probes": PROBES,
        "samples_ms": samples,
        "summary_ms": {name: {"median": statistics.median(values), "exploratory_p95": sorted(values)[18]}
                       for name, values in samples.items()},
        "controls": controls,
    }, indent=2))


if __name__ == "__main__":
    main()
