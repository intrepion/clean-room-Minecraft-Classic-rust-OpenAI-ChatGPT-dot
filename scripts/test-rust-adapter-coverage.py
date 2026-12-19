"""Checks for the desktop source-line union."""
from pathlib import Path
import runpy
import unittest

HELPER = runpy.run_path(str(Path(__file__).with_name("report-rust-adapter-coverage.py")))


class DesktopCoverageChecks(unittest.TestCase):
    def test_combines_source_lines_without_double_counting_shared_ones(self):
        unit = {"main.rs": {1: True, 2: False}}
        smoke = {"main.rs": {1: True, 2: True, 3: False}, "gpu.rs": {9: True}}
        merged = HELPER["combine_desktop_lines"](unit, smoke)
        self.assertEqual(merged, {
            "lines": {"covered": 3, "count": 4},
            "additional_covered_lines": {"main.rs": 1, "gpu.rs": 1},
        })

    def test_filters_non_desktop_lines_and_accepts_duplicate_counters(self):
        root = HELPER["ROOT"]
        samples = (
            f"SF:{root}/crates/desktop/src/main.rs\nDA:2,0\nDA:2,7\nDA:3,0\nend_of_record\n"
            f"SF:{root}/crates/core/src/lib.rs\nDA:2,10\nend_of_record\n"
        )
        self.assertEqual(HELPER["desktop_lcov"](samples), {"main.rs": {2: True, 3: False}})


if __name__ == "__main__":
    unittest.main()
