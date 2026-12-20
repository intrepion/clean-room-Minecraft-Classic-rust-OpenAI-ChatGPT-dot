"""Run with python3 -B scripts/test-desktop-launch-report.py on Linux."""
import importlib.util
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "desktop_report", Path(__file__).with_name("desktop-launch-report.py")
)
report = importlib.util.module_from_spec(spec)
spec.loader.exec_module(report)


class LaunchReportTest(unittest.TestCase):
    def run_fixture(self, command, **options):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            data = root / "data"
            data.mkdir()
            game = root / "fixture"
            game.write_text("#!/bin/sh\n" + command + "\n")
            game.chmod(0o700)
            with patch.dict(os.environ, {"XDG_DATA_HOME": str(data)}):
                return report.launch(str(game), 2, **options)

    def test_tracks_fresh_launches_and_metrics(self):
        result = self.run_fixture("printf '%s\\n' 'desktop smoke: presented one frame'")
        self.assertEqual(len(result["samples"]), 2)
        self.assertTrue(all(row["launch_present_exit_ms"] > 0 for row in result["samples"]))
        self.assertEqual(len(result["binary_sha256"]), 64)

    def test_rejects_success_exit_without_frame(self):
        with self.assertRaisesRegex(RuntimeError, "did not present"):
            self.run_fixture("exit 0")

    def test_rejects_write_to_data_directory(self):
        with self.assertRaisesRegex(RuntimeError, "unexpectedly wrote"):
            self.run_fixture(
                'touch "$XDG_DATA_HOME/save"; '
                "printf '%s\\n' 'desktop smoke: presented one frame'"
            )

    def test_requires_adapter_in_hardware_report(self):
        with self.assertRaisesRegex(RuntimeError, "No verified hardware"):
            self.run_fixture("echo 'desktop smoke: presented one frame'", hardware_gl=True)

    def test_identifies_hardware_adapter(self):
        result = self.run_fixture(
            'test "$1" = --smoke-hardware-gl || exit 1; '
            "echo 'desktop hardware GL adapter: Fixture GPU'; "
            "echo 'desktop smoke: presented one frame'",
            hardware_gl=True,
        )
        self.assertEqual(result["hardware_gl_adapter"], "Fixture GPU")

    def test_nearest_rank(self):
        self.assertEqual(report.summary(list(range(1, 21))), {"median": 10.5, "p95": 19})


if __name__ == "__main__":
    unittest.main()
