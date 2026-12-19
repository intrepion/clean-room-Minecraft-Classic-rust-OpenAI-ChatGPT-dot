"""Check the exact signed test APK on a disposable Android emulator."""
import argparse
from dataclasses import dataclass
import hashlib
from pathlib import Path
import re
import struct
import subprocess
import time

PACKAGE = "com.intrepion.ochrereach"
COMPONENT = f"{PACKAGE}/.MainActivity"


@dataclass(frozen=True)
class Samples:
    width: int
    height: int
    sky: int
    terrain: int

    @property
    def visible(self):
        return self.sky >= 18 and self.terrain >= 18


def shows_island(dump):
    pattern = rf"\b(?:topResumedActivity|mResumedActivity)[:=]\s*ActivityRecord\{{\S+\s+u\d+\s+{re.escape(COMPONENT)}\s"
    return re.search(pattern, dump) is not None


def sample_frame(raw):
    if len(raw) < 16:
        raise ValueError("Missing raw framebuffer header")
    width, height, pixel_format, _ = struct.unpack_from("<4I", raw)
    if not (32 <= width <= 4096 and 32 <= height <= 4096 and pixel_format in (1, 2)):
        raise ValueError("Expected a bounded RGBA8888 or RGBX8888 framebuffer")
    if len(raw) != 16 + width * height * 4:
        raise ValueError("Raw framebuffer size did not match its header")
    sky = terrain = 0
    # Skip the system bars, controls and the middle crosshair. A launcher
    # frame is additionally excluded by the resumed-activity check.
    for y in range(3, 21):
        for x in range(2, 22):
            if x in (11, 12, 13) and y in (11, 12, 13):
                continue
            offset = 16 + ((y * height // 24) * width + x * width // 24) * 4
            r, g, b = raw[offset:offset + 3]
            sky += abs(r - 133) + abs(g - 184) + abs(b - 186) <= 20
            terrain += r >= 75 and r >= g + 17 and g >= b + 9
    return Samples(width, height, sky, terrain)


class Emulator:
    def __init__(self, serial):
        if not re.fullmatch(r"emulator-[0-9]+", serial):
            raise ValueError("Use an explicit emulator-NNNN serial, not a physical device")
        self.serial = serial

    def adb(self, *args, timeout=15):
        return subprocess.run(
            ("adb", "-s", self.serial, *args), capture_output=True,
            check=True, timeout=timeout,
        ).stdout

    def shell(self, *args):
        return self.adb("shell", *args).decode("utf-8", errors="replace").strip()

    def occupied(self):
        return f"package:{PACKAGE}" in self.shell("pm", "list", "packages", PACKAGE).splitlines()

    def verify_idle_emulator(self):
        if (self.shell("getprop", "ro.kernel.qemu") != "1"
                or self.shell("getprop", "sys.boot_completed") != "1"):
            raise RuntimeError("Use a fully booted, disposable Android emulator")
        if self.shell("getconf", "PAGE_SIZE") != "16384":
            raise RuntimeError("The emulator is not configured for 16 KiB pages")
        if self.shell("getprop", "ro.product.cpu.abi") not in ("arm64-v8a", "x86_64"):
            raise RuntimeError("The emulator ABI is not packaged in this APK")
        if self.occupied():
            raise RuntimeError("The app is already installed; existing data will not be touched")

    def launch_frame(self):
        outcome = self.adb("shell", "am", "start", "-W", "-n", COMPONENT, timeout=45)
        if b"Status: ok" not in outcome:
            raise RuntimeError("Android did not report a successful activity launch")
        for _ in range(10):
            if shows_island(self.shell("dumpsys", "activity", "activities")):
                candidate = sample_frame(self.adb("exec-out", "screencap"))
                if candidate.visible and shows_island(self.shell("dumpsys", "activity", "activities")):
                    return candidate
            time.sleep(1)
        raise RuntimeError("No focused Ochre Reach frame with both sky and terrain")


def verify(apk, serial):
    emulator = Emulator(serial)
    emulator.verify_idle_emulator()
    with apk.open("rb") as content:
        print(f"Test APK SHA-256: {hashlib.file_digest(content, 'sha256').hexdigest()}", flush=True)
    result = emulator.adb("install", str(apk), timeout=90)
    if b"Success" not in result:
        raise RuntimeError("APK install did not report success")
    try:
        initial = emulator.launch_frame()
        print(f"Initial launch (16 KiB): {initial}", flush=True)
        emulator.shell("am", "force-stop", PACKAGE)
        reopened = emulator.launch_frame()
        print(f"Process relaunch (16 KiB): {reopened}", flush=True)
    finally:
        result = emulator.adb("uninstall", PACKAGE)
        if b"Success" not in result:
            raise RuntimeError("Could not remove the disposable test package")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    parser.add_argument("--disposable", required=True, action="store_true",
                        help="attest that this is a fresh test emulator with no personal apps")
    parser.add_argument("apk", type=Path)
    args = parser.parse_args()
    verify(args.apk.resolve(strict=True), args.serial)
