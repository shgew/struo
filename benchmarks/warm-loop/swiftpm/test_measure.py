import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import measure


class EvidenceTests(unittest.TestCase):
    def test_failed_build_is_retained_before_aborting(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            binary = root / "struo"
            binary.write_text("fixture binary")
            output = root / "evidence"
            args = ["measure.py", "--before", str(binary), "--skip-discovery",
                    "--output", str(output)]

            def run(argv, **kwargs):
                if argv[0] == "git":
                    return real_run(argv, **kwargs)
                return subprocess.CompletedProcess(argv, 17, b"", b"compiler failed")

            real_run = subprocess.run
            with (patch.object(sys, "argv", args), patch("subprocess.check_output", return_value="test"),
                  patch("subprocess.run", side_effect=run), self.assertRaisesRegex(RuntimeError, "compiler failed")):
                measure.main()
            row = json.loads((output / "samples.jsonl").read_text())
            self.assertEqual((row["exit_status"], row["expected_value"], row["verified_value"]), (17, "12", None))
            self.assertGreater(row["wall_ns"], 0)
            self.assertIn("compiler failed", row["error"])
            self.assertFalse((output / "summary.json").exists())


if __name__ == "__main__":
    unittest.main()
