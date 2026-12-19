"""Unit checks for the isolated emulator's raw framebuffer and focus parsing."""
import struct
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from android_runtime import Emulator, sample_frame, shows_island, verify


class RuntimeChecks(unittest.TestCase):
    def test_requires_the_ochre_activity_to_be_top_resumed(self):
        activity = "com.intrepion.ochrereach/.MainActivity"
        self.assertTrue(shows_island(f"  topResumedActivity=ActivityRecord{{a u0 {activity} t1}}"))
        self.assertFalse(shows_island(f"  * Hist #0: ActivityRecord{{a u0 {activity} t1}}"))
        self.assertFalse(shows_island(f"  topResumedActivity=ActivityRecord{{a u0 other/{activity} t1}}"))

    def test_samples_coexisting_sky_and_ochre(self):
        sky = bytes([133, 184, 186, 255])
        land = bytes([151, 76, 38, 255])
        for format_id in (1, 2):
            header = struct.pack("<4I", 120, 120, format_id, 0)
            self.assertEqual(sample_frame(header + (sky * 120 + land * 120) * 60).width, 120)
            self.assertTrue(sample_frame(header + sky * 7_200 + land * 7_200).visible)
            self.assertFalse(sample_frame(header + sky * 14_400).visible)
            self.assertFalse(sample_frame(header + bytes(4 * 14_400)).visible)

    def test_rejects_bad_headers_and_short_frames(self):
        for data in (b"PNG", struct.pack("<4I", 120, 120, 99, 0),
                     struct.pack("<4I", 120, 120, 1, 0) + bytes(10)):
            with self.assertRaises(ValueError):
                sample_frame(data)


    def test_existing_install_refuses_to_run(self):
        device = Emulator("emulator-5554")
        with patch.object(device, "shell", side_effect=["1", "1", "16384", "arm64-v8a",
                                                        "package:com.intrepion.ochrereach"]):
            with self.assertRaisesRegex(RuntimeError, "already installed"):
                device.verify_idle_emulator()
        with self.assertRaises(ValueError):
            Emulator("physical-serial")

    def test_failed_launch_uninstalls_only_the_fresh_test_package(self):
        with tempfile.TemporaryDirectory() as folder, patch("android_runtime.Emulator") as fake:
            apk = Path(folder) / "test.apk"
            apk.write_bytes(b"fake APK for command sequencing")
            device = fake.return_value
            device.adb.return_value = b"Success"
            device.launch_frame.side_effect = RuntimeError("no frame")
            with patch("builtins.print"), self.assertRaisesRegex(RuntimeError, "no frame"):
                verify(apk, "emulator-5554")
            device.verify_idle_emulator.assert_called_once()
            self.assertEqual([x.args for x in device.adb.call_args_list], [
                ("install", str(apk)), ("uninstall", "com.intrepion.ochrereach"),
            ])


if __name__ == "__main__":
    unittest.main()
