"""Verify the hosted graphics report does not accept exit status alone."""
import runpy
from pathlib import Path
import sys
import unittest

first_frame = runpy.run_path(str(Path(__file__).with_name("desktop-first-frame.py")))["first_frame"]
marker = "desktop smoke: presented one frame"


class FirstFrameTest(unittest.TestCase):
    def run_child(self, code, **kwargs):
        return first_frame([sys.executable, "-c", code], "dx12", **kwargs)

    def test_requires_frame_and_successful_exit(self):
        self.assertTrue(self.run_child(f"print({marker!r})")[0])
        self.assertFalse(self.run_child("pass")[0])
        self.assertFalse(self.run_child(f"print({marker!r}); raise SystemExit(3)")[0])
        self.assertFalse(self.run_child(f"print('not proof: ' + {marker!r})")[0])

    def test_queued_redraw_can_report_a_second_frame(self):
        self.assertTrue(self.run_child(f"print({marker!r}); print({marker!r})")[0])

    def test_timeout_and_unexpected_save_are_not_passes(self):
        self.assertFalse(self.run_child("import time; time.sleep(1)", timeout=0.05)[0])
        self.assertFalse(self.run_child(
            f"open('island.save', 'w').close(); print({marker!r})"
        )[0])

    def test_runner_forces_requested_backend_and_disposable_save_folder(self):
        code = (
            "import os; "
            "assert os.environ['WGPU_BACKEND'] == 'dx12'; "
            "assert os.path.samefile(os.environ['LOCALAPPDATA'], '.'); "
            f"print({marker!r})"
        )
        self.assertTrue(self.run_child(code)[0])


if __name__ == "__main__":
    unittest.main()
