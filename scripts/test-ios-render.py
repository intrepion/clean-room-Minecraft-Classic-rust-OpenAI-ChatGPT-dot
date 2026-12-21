"""Exercise first-frame verification without a hosted simulator."""
import io
import pathlib
import runpy
import subprocess
import tempfile
import unittest
from contextlib import redirect_stdout
from unittest.mock import patch


capture = runpy.run_path(
    str(pathlib.Path(__file__).with_name("verify-ios-render.py"))
)["verify_frame"]


class FrameTest(unittest.TestCase):
    def run_case(self, captures, scores):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            with (
                patch.dict(capture.__globals__, {"sim": captures, "run": scores}),
                patch.object(capture.__globals__["time"], "sleep"),
                redirect_stdout(io.StringIO()),
            ):
                capture("phone", root, "sampler")

    def test_timeout_then_valid_frame_only_samples_fresh_capture(self):
        paths = []

        def screenshot(*args, **kwargs):
            frame = pathlib.Path(args[-1])
            paths.append(frame)
            frame.write_bytes(b"partial" if len(paths) == 1 else b"fresh")
            if len(paths) == 1:
                raise subprocess.TimeoutExpired(args, kwargs["timeout"])

        def sampler(binary, frame, **_):
            self.assertEqual(binary, "sampler")
            self.assertEqual(pathlib.Path(frame).read_bytes(), b"fresh")
            return subprocess.CompletedProcess([], 0)

        self.run_case(screenshot, sampler)
        self.assertEqual(len(set(paths)), 2)

    def test_all_capture_timeouts_fail_without_sampling(self):
        def screenshot(*args, **kwargs):
            raise subprocess.TimeoutExpired(args, kwargs["timeout"])

        def sampler(*args, **kwargs):
            self.fail("No completed screenshot should reach the sampler")

        with self.assertRaisesRegex(RuntimeError, "No iOS screenshot completed"):
            self.run_case(screenshot, sampler)

    def test_successful_captures_still_require_expected_pixels(self):
        with self.assertRaisesRegex(RuntimeError, "expected terrain and sky"):
            self.run_case(lambda *a, **kw: None,
                          lambda *a, **kw: subprocess.CompletedProcess([], 1))


if __name__ == "__main__":
    unittest.main()
