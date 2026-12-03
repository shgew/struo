from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import shutil
import tempfile
import unittest

from compare import summarize


RUN = Path(__file__).parent / "runs/2026-12-03-4d143382-600"


class SummaryTests(unittest.TestCase):
    def test_complete_run_reproduces_the_retained_report(self):
        with tempfile.TemporaryDirectory() as temporary, redirect_stdout(io.StringIO()):
            output = Path(temporary)
            for name in ("meta.json", "samples.jsonl", "validation.jsonl"):
                shutil.copyfile(RUN / name, output / name)
            summarize(output)
            self.assertEqual((output / "RESULTS.md").read_bytes(), (RUN / "RESULTS.md").read_bytes())

    def test_missing_untimed_build_cannot_publish_report(self):
        for phase in ("prime", "revert"):
            for tool in ("xcodebuild", "struo"):
                with self.subTest(phase=phase, tool=tool), tempfile.TemporaryDirectory() as temporary:
                    output = Path(temporary)
                    shutil.copyfile(RUN / "meta.json", output / "meta.json")
                    trial = f"{phase}--{tool}--0"
                    for name, key, dropped in (("samples.jsonl", "log", f"raw/{trial}"),
                                               ("validation.jsonl", "trial", trial)):
                        lines = (RUN / name).read_text().splitlines(keepends=True)
                        (output / name).write_text("".join(line for line in lines if json.loads(line)[key] != dropped))
                    with redirect_stdout(io.StringIO()), self.assertRaisesRegex(ValueError, f"Incomplete or failed benchmark: {phase}"):
                        summarize(output)
                    self.assertFalse((output / "RESULTS.md").exists())
