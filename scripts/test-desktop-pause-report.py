"""Check the pause report's Linux counters without creating any windows."""
from pathlib import Path
import runpy
import unittest

probe = runpy.run_path(str(Path(__file__).with_name("desktop-focus-input.py")))


class PauseCounters(unittest.TestCase):
    def test_edit_fixture_alternates_and_ends_on_one_removed_voxel(self):
        events = []
        probe["alternating_edits"](events.append, events.append)
        self.assertEqual(events, ["c", 0.25, "p", 0.25] * 20 + ["c", 0.25])
        removed = probe["removed_voxel"]
        self.assertEqual(removed(bytes([0, 2, 1]), bytes([0, 0, 1])), 1)
        for changed in (bytes([0, 2, 1]), bytes([0, 1, 1]), bytes([0, 0, 0])):
            with self.assertRaises(RuntimeError):
                removed(bytes([0, 2, 1]), changed)

    def test_repeatable_walk_alternates_and_releases_the_final_key(self):
        events = []
        probe["alternating_walk"](events.append, events.append)
        self.assertEqual(events, ["w"] + [0.5, "Wb", 0.5, "Bw"] * 10 + [0.5, "W"])

    def test_cpu_ticks_exclude_children_and_handle_spaces_and_parentheses(self):
        fields = ["S"] + ["0"] * 10 + ["20", "3", "91", "17"]
        self.assertEqual(probe["cpu_ticks"]("123 (odd ) name) " + " ".join(fields)), 23)

    def test_memory_reports_current_and_lifetime_peak_not_virtual_size(self):
        read = probe["process_memory"]
        self.assertEqual(read("VmSize: 4000 kB\nVmHWM:\t2000 kB\nVmRSS: 1000 kB\n"),
                         {"rss_kib": 1000, "lifetime_peak_rss_kib": 2000})
        for status in ("VmRSS: 1000 kB\n", "VmHWM: 2000 kB\nVmRSS: 1 MB\n",
                       "VmHWM: 2000 kB\nVmRSS: 0 kB\n",
                       "VmHWM: 2000 kB\nVmRSS: 1 kB\nVmRSS: 2 kB\n"):
            with self.subTest(status=status), self.assertRaises(RuntimeError):
                read(status)

    def test_only_non_null_surface_buffer_attachments_count(self):
        log = b"""
[ 10.000]  -> wl_surface@32.commit()
[ 10.001]  -> wl_surface@32.attach(nil, 0, 0)
[ 10.002]  -> wl_surface@32.attach(wl_buffer@40, 0, 0)
[ 10.003]  -> wl_surface@32.commit()
[ 10.004]  -> wl_surface#32.attach(wl_buffer#42, 0, 0)
"""
        self.assertEqual(probe["attached_buffers"](log), 2)


    def test_drm_deduplicates_clients_and_ignores_non_time_fields(self):
        entry = "drm-driver: aurora\ndrm-client-id: {}\ndrm-engine-vertex: {} ns"
        base = entry.format(11, 5)
        read = probe["drm_engine_counters"]
        before = read([base, entry.format(11, 7), entry.format(12, 3)])
        after = read([entry.format(11, 20), entry.format(12, 8) + "\ndrm-engine-capacity-vertex: 1"])
        self.assertEqual(len(before), 2)
        self.assertEqual(probe["drm_engine_delta"](before, after), {"vertex": 18})

    def test_drm_fails_on_missing_changed_or_regressing_counters(self):
        with self.assertRaisesRegex(RuntimeError, "No per-client"):
            probe["drm_engine_counters"](["drm-driver: aurora\ndrm-engine-vertex: 1 ns"])
        delta = probe["drm_engine_delta"]
        vertex = ("aurora", "11", "vertex")
        with self.assertRaisesRegex(RuntimeError, "changed"):
            delta({vertex: 5}, {})
        with self.assertRaisesRegex(RuntimeError, "backward"):
            delta({vertex: 5}, {vertex: 4})


if __name__ == "__main__":
    unittest.main()
