"""Unit exercises for the ELF layout verifier; no Android SDK required."""
import pathlib
import runpy
import unittest

verify = runpy.run_path(pathlib.Path(__file__).with_name("verify-android-apk.py"))["verify_headers"]
LOAD = "LOAD 0x002000 0x006000 0x006000 0x001000 0x002000 RW 0x4000"


class AlignmentTests(unittest.TestCase):
    def test_aligned_load(self):
        verify(LOAD)

    def test_small_or_incongruent_load_rejected(self):
        for header in (LOAD.replace("0x4000", "0x1000"), LOAD.replace("0x002000", "0x001000", 1)):
            with self.subTest(header=header), self.assertRaises(ValueError):
                verify(header)

    def test_unaligned_relro_at_load_end_allowed(self):
        verify(LOAD + "\nGNU_RELRO 0x003000 0x007000 0x007000 0x000500 0x001000 R 0x1")
        verify(LOAD.replace("0x002000 RW", "0x001000 RW")
               + "\nGNU_RELRO 0x002000 0x006000 0x006000 0x000500 0x001000 R 0x1")

    def test_unaligned_relro_with_more_loadable_data_rejected(self):
        with self.assertRaises(ValueError):
            verify(LOAD + "\nGNU_RELRO 0x002000 0x006000 0x006000 0x000500 0x001000 R 0x1")

    def test_missing_segments_rejected(self):
        with self.assertRaises(ValueError):
            verify("no program headers")


if __name__ == "__main__":
    unittest.main()
