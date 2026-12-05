"""Separate instrumented diagnostics, never pooled with unprofiled timings."""
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys

OUT = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("driver", OUT / "original-driver.py")
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)
driver.OUT = OUT


def main():
    scenario, variant = sys.argv[1:]
    directory = OUT / f"{scenario}-{variant}"
    assert not directory.exists()
    directory.mkdir()
    (OUT / "raw").mkdir(exist_ok=True)
    binary = Path(f"/home/user/helix-benchmark-state/struo-round-profile-{variant}")
    driver.fresh(scenario, 1)
    driver.STRUO = list(driver.STRUO)
    driver.STRUO[3] = str(binary)
    driver.ENV["STRUO_EXPANSION_PROFILE"] = str(directory)
    driver.save(f"{scenario}-{variant}-meta.json", dict(
        binary_sha256=driver.digest(binary),
        source_patch=subprocess.check_output(["git", "diff", "HEAD", "--", "crates"], cwd=driver.ROOT).decode(),
        method="One separately instrumented fresh-checkout build; Starlark TimeFlame and per-expansion phase clocks; not benchmark statistics",
        profiler_units="TimeFlame integer milliseconds, rounded per stack; phase clocks in seconds",
        prior_metadata=json.loads((OUT.parent / "2026-12-03-87c02a0c-selected-lowering/meta.json").read_text())))
    output = driver.measure(scenario, 1, "struo")
    reference = OUT.parent / "2026-12-03-87c02a0c-selected-lowering/raw"
    assert output == [(reference / f"{scenario}-1-candidate.{flag}").read_bytes()
                      for flag in ("version", "help")]
    for path in (OUT / "raw").glob(f"{scenario}-1-struo.*"):
        path.rename(path.with_name(path.name.replace("-struo.", f"-{variant}.")))
    shutil.copy2(OUT / "artifact-checks.json", OUT / f"{scenario}-{variant}-checks.json")
    print(f"{len(list(directory.glob('*.json')))} expansion profiles; outputs match pinned reference")


if __name__ == "__main__":
    main()
