"""Check the pause report's Linux counters without creating any windows."""
from pathlib import Path
import runpy
import unittest

probe = runpy.run_path(str(Path(__file__).with_name("desktop-focus-input.py")))


class PauseCounters(unittest.TestCase):
    def test_cpu_ticks_exclude_children_and_handle_spaces_and_parentheses(self):
        fields = ["S"] + ["0"] * 10 + ["20", "3", "91", "17"]
        self.assertEqual(probe["cpu_ticks"]("123 (odd ) name) " + " ".join(fields)), 23)

    def test_only_non_null_surface_buffer_attachments_count(self):
        log = b"""
[ 10.000]  -> wl_surface@32.commit()
[ 10.001]  -> wl_surface@32.attach(nil, 0, 0)
[ 10.002]  -> wl_surface@32.attach(wl_buffer@40, 0, 0)
[ 10.003]  -> wl_surface@32.commit()
[ 10.004]  -> wl_surface#32.attach(wl_buffer#42, 0, 0)
"""
        self.assertEqual(probe["attached_buffers"](log), 2)


if __name__ == "__main__":
    unittest.main()
