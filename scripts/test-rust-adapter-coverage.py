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

    def test_resize_adds_only_lines_missed_by_tests_and_first_frame(self):
        unit = {"main.rs": {1: True, 2: False}}
        frame = {"main.rs": {1: False, 2: True, 3: False}}
        resize = {"main.rs": {2: True, 3: True, 4: False}, "gpu.rs": {9: True}}
        first = HELPER["union_line_hits"](unit, frame)
        self.assertEqual(first, {"main.rs": {1: True, 2: True, 3: False}})
        self.assertEqual(HELPER["combine_desktop_lines"](first, resize), {
            "lines": {"covered": 4, "count": 5},
            "additional_covered_lines": {"gpu.rs": 1, "main.rs": 1},
        })

    def test_interactive_profiles_require_all_exact_clean_exit_pids(self):
        check = HELPER["verify_focus_profiles"]
        output = "desktop coverage closed game PIDs: 21 22 23\n"
        profiles = [Path(f"focus-{pid}.profraw") for pid in (21, 22, 23)]
        check(output, profiles)
        for invalid in ([*profiles[:2]], [*profiles[:2], Path("focus-24.profraw")],
                        [*profiles, Path("focus-24.profraw")]):
            with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                check(output, invalid)
        for invalid in ("", output * 2, output.replace("22", "21")):
            with self.subTest(invalid=invalid), self.assertRaises(RuntimeError):
                check(invalid, profiles)

    def test_server_startup_uses_binary_not_a_test_harness(self):
        target = {"name": "ochre-server", "kind": ["bin"]}
        executable = {"target": target, "profile": {"test": False}, "executable": "/server"}
        harness = {"target": target, "profile": {"test": True}, "executable": "/harness"}
        choose = HELPER["native_server_executable"]
        self.assertEqual(choose([harness, executable]), "/server")
        with self.assertRaises(RuntimeError):
            choose([harness])

    def test_filters_non_desktop_lines_and_accepts_duplicate_counters(self):
        root = HELPER["ROOT"]
        samples = (
            f"SF:{root}/crates/desktop/src/main.rs\nDA:2,0\nDA:2,7\nDA:3,0\nend_of_record\n"
            f"SF:{root}/crates/core/src/lib.rs\nDA:2,10\nend_of_record\n"
        )
        self.assertEqual(HELPER["desktop_lcov"](samples), {"main.rs": {2: True, 3: False}})


if __name__ == "__main__":
    unittest.main()
