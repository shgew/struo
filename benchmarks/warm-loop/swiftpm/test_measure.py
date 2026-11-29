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

    def test_revert_build_and_clean_build_are_independent_controls(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            binary = root / "struo"
            binary.write_text("fixture binary")
            output = root / "evidence"
            args = ["measure.py", "--before", str(binary), "--skip-discovery",
                    "--rounds", "1", "--output", str(output)]
            log = root / "session.log"
            log.touch()
            states = []

            def build(_, workspace, env, native):
                self.assertTrue(Path(env["HOME"]).is_dir())
                core = (workspace / measure.CORE).read_text().split()[-2]
                leaf = (workspace / measure.LEAF).read_text().split()[-1][:-1]
                states.append((workspace.parent.name, (workspace / "result").exists(), core, leaf))
                (workspace / "result").write_text(str(int(core) + int(leaf)))
                return 1, subprocess.CompletedProcess([], 0, b"", b""), [log]

            def verify(workspace, expected, native):
                actual = (workspace / "result").read_text()
                self.assertEqual(actual, str(expected))
                return actual

            with (patch.object(sys, "argv", args), patch("subprocess.check_output", return_value="test"),
                  patch.object(measure, "run", side_effect=build), patch.object(measure, "verify", side_effect=verify)):
                measure.main()
            controls = json.loads((output / "controls.json").read_text())
            self.assertEqual(controls, {"before": {"leaf_revert": "12", "core_revert": "12", "clean": "12"}})
            self.assertEqual(states[-3:], [("leaf", True, "10", "2"), ("core", True, "10", "2"),
                                          ("clean", False, "10", "2")])
            self.assertEqual(states[2:6], [("leaf", False, "10", "2"), ("leaf", True, "10", "3"),
                                           ("core", False, "10", "2"), ("core", True, "11", "2")])
            samples = [json.loads(line) for line in (output / "samples.jsonl").read_text().splitlines()]
            raw_controls = [json.loads(line) for line in (output / "controls.jsonl").read_text().splitlines()]
            self.assertEqual(len(samples), 6)
            self.assertTrue(all("control" not in row for row in samples))
            self.assertEqual([row["control"] for row in raw_controls], ["leaf_revert", "core_revert", "clean"])
            summary = json.loads((output / "summary.json").read_text())
            self.assertTrue(all(cell["before"]["count"] == 1 for cell in summary.values()))

    def test_stale_membership_outputs_fail_without_losing_paired_samples(self):
        for stale_on_add in (True, False):
            with self.subTest(stale_on_add=stale_on_add), TemporaryDirectory() as directory:
                root = Path(directory)
                binary = root / "struo"
                binary.touch()
                output = root / "evidence"
                args = ["measure.py", "--before", str(binary), "--after", str(binary),
                        "--skip-discovery", "--rounds", "1", "--source-membership-controls",
                        "--output", str(output)]
                log = root / "session.log"
                log.touch()
                retained = []

                def build(_, workspace, env, native):
                    scenario = workspace.parent.name
                    mode = workspace.parent.parent.name
                    executable = workspace / ".struo/out/example/Runner"
                    executable.parent.mkdir(parents=True, exist_ok=True)
                    if scenario == "membership":
                        added = (workspace / "Sources/Runner/Feature.swift").exists()
                        if mode == "after":
                            retained.append(tuple((workspace / path).read_bytes()
                                                  for path in (measure.LEAF, measure.CORE, "Package.swift")))
                        if mode == "before" and executable.exists() and added == stale_on_add:
                            return 1, subprocess.CompletedProcess([], 0, b"", b""), [log]
                        value = 49 if added else 12
                    else:
                        core = (workspace / measure.CORE).read_text().split()[-2]
                        leaf = (workspace / measure.LEAF).read_text().split()[-1][:-1]
                        value = int(core) + int(leaf)
                    executable.write_text(f"#!/bin/sh\nprintf '%s\\n' {value}\n")
                    executable.chmod(0o700)
                    return 1, subprocess.CompletedProcess([], 0, b"", b""), [log]

                real_check_output = subprocess.check_output
                with (patch.object(sys, "argv", args), patch("subprocess.check_output", side_effect=lambda argv, **kwargs:
                      "test" if argv[0] in ("xcrun", "xcodebuild", "sw_vers") else real_check_output(argv, **kwargs)),
                      patch.object(measure, "run", side_effect=build),
                      self.assertRaisesRegex(RuntimeError, "source membership controls failed")):
                    measure.main()
                summary = json.loads((output / "summary.json").read_text())
                self.assertEqual(summary["leaf"]["before"]["count"], 1)
                controls = json.loads((output / "controls.json").read_text())
                self.assertEqual([controls["after"][name] for name in ("membership_seed", "source_add", "source_remove")],
                                 ["12", "49", "12"])
                self.assertEqual(retained, [retained[0]] * 3)
                failed = [row for line in (output / "controls.jsonl").read_text().splitlines()
                          if "error" in (row := json.loads(line))]
                self.assertEqual(len(failed), 1)
                self.assertEqual(failed[0]["control"], "source_add" if stale_on_add else "source_remove")
                self.assertIsNone(failed[0]["verified_value"])

    def test_failed_revert_with_corrupt_log_retains_status_and_diagnostics(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            binary = root / "struo"
            binary.write_text("fixture binary")
            output = root / "evidence"
            args = ["measure.py", "--before", str(binary), "--skip-discovery",
                    "--rounds", "1", "--output", str(output)]
            valid = root / "valid.log"
            valid.write_text('{"fields":{"command":"build"}}\n')
            corrupt = root / "corrupt.log"
            corrupt.write_text("{")
            success = (1, subprocess.CompletedProcess([], 0, b"", b""), [valid])
            failure = (21, subprocess.CompletedProcess([], 17, b"", b"revert failed"), [corrupt, valid])
            with (patch.object(sys, "argv", args), patch("subprocess.check_output", return_value="test"),
                  patch.object(measure, "run", side_effect=[*([success] * 6), failure]),
                  patch.object(measure, "verify", return_value="12"), self.assertRaises(ValueError)):
                measure.main()
            row = json.loads((output / "controls.jsonl").read_text())
            self.assertEqual((row["control"], row["exit_status"], row["wall_ns"], row["stderr"]),
                             ("leaf_revert", 17, 21, "revert failed"))
            self.assertTrue(row["error"])
            self.assertFalse((output / "summary.json").exists())


if __name__ == "__main__":
    unittest.main()
