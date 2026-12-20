"""Check commit cadence parsing without a compositor or a GPU."""
from pathlib import Path
import runpy
import unittest

probe = runpy.run_path(str(Path(__file__).with_name("desktop-focus-input.py")))
top = b"""[01:01:00.000000]  -> xdg_wm_base#14.get_xdg_surface(new id xdg_surface#21, wl_surface#20)
[01:01:00.000100]  -> xdg_surface#21.get_toplevel(new id xdg_toplevel#22)
[01:01:00.000200]  -> xdg_toplevel#22.set_title("Ochre Reach | WASD")
"""


class Cadence(unittest.TestCase):
    def test_one_game_surface_and_only_fresh_buffer_commits(self):
        setup = top + b'[01:01:00.000300]  -> wl_surface#20.attach(wl_buffer#30, 0, 0)\n'
        trace = b"""[01:01:00.000310]  -> wl_surface#20.commit()
[01:01:00.000330]  -> wl_surface#99.attach(wl_buffer#30, 0, 0)
[01:01:00.000340]  -> wl_surface#99.commit()
[01:01:00.000350]  -> wl_surface#20.attach(wl_buffer#30, 0, 0)
[01:01:00.000360]  -> wl_surface#20.attach(nil, 0, 0)
[01:01:00.000370]  -> wl_surface#20.commit()
[01:01:00.000390] {mesa egl surface queue}  -> wl_surface#20.attach(wl_buffer#30, 0, 0)
[01:01:00.000400] {mesa egl surface queue}  -> wl_surface#20.commit()
[01:01:00.000410]  -> wl_surface#20.commit()
[01:01:00.016390]  -> wl_surface#20.attach(wl_buffer#34, 0, 0)
[01:01:00.016400]  -> wl_surface#20.commit()
"""
        self.assertEqual(probe["game_commit_intervals"](setup, trace), [16000])

    def test_millisecond_trace_and_midnight_rollover(self):
        for start, end in [(b" 35.000", b" 51.667"),
                           (b"23:59:59.991000", b"00:00:00.007667")]:
            trace = b"".join(b"[" + t + b"]  -> wl_surface#20.attach(wl_buffer#30, 0, 0)\n["
                             + t + b"]  -> wl_surface#20.commit()\n" for t in (start, end))
            self.assertEqual(probe["game_commit_intervals"](top, trace), [16667])

    def test_rejects_ambiguous_surface_and_clock_regression(self):
        with self.assertRaisesRegex(RuntimeError, "single game surface"):
            probe["game_commit_intervals"](top + top.replace(b"#20", b"#90").replace(
                b"#21", b"#91").replace(b"#22", b"#92"), b"")
        trace = b"""[ 35.000]  -> wl_surface#20.attach(wl_buffer#30, 0, 0)
[ 35.000]  -> wl_surface#20.commit()
[ 34.999]  -> wl_surface#20.attach(wl_buffer#30, 0, 0)
[ 34.999]  -> wl_surface#20.commit()
"""
        with self.assertRaisesRegex(RuntimeError, "timestamps"):
            probe["game_commit_intervals"](top, trace)


if __name__ == "__main__":
    unittest.main()
