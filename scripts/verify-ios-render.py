"""Launch the exact bundle on a throwaway iPhone simulator and sample its frame."""
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import time


def run(*args, timeout=30, capture=False, check=True):
    return subprocess.run(args, timeout=timeout, check=check, text=True, capture_output=capture)


def sim(*args, **kwargs):
    return run("xcrun", "simctl", *args, **kwargs)


def pick_device(catalog):
    candidates = []
    for runtime in catalog["runtimes"]:
        if not runtime["isAvailable"] or not re.fullmatch(r"\d+(\.\d+)+", runtime["version"]):
            continue
        if not runtime["identifier"].startswith("com.apple.CoreSimulator.SimRuntime.iOS-"):
            continue
        version = tuple(map(int, runtime["version"].split(".")))
        if version[0] < 17:
            continue
        for device in runtime.get("supportedDeviceTypes", ()):
            if device.get("productFamily") == "iPhone":
                candidates.append((version, runtime["identifier"], device["identifier"]))
    if not candidates:
        raise RuntimeError("No installed iOS 17+ iPhone simulator runtime")
    _, runtime, device = max(candidates)
    return runtime, device


def verify(app):
    catalog = json.loads(sim("list", "runtimes", "-j", capture=True).stdout)
    runtime, device = pick_device(catalog)
    print(f"iOS render smoke: {runtime} on {device}", flush=True)
    source = pathlib.Path(__file__).resolve().parent.parent / "clients/ios/Tests/TerrainPixels.swift"
    with tempfile.TemporaryDirectory(prefix="ochre-ios-render-") as folder:
        root = pathlib.Path(folder)
        sampler = str(root / "sampler")
        run("xcrun", "swiftc", "-parse-as-library", "-O", str(source), "-o", sampler, timeout=75)
        phone = sim("create", "Ochre Reach smoke", device, runtime, capture=True).stdout.strip()
        try:
            sim("boot", phone)
            sim("bootstatus", phone, "-b", timeout=165)
            # The sampler ignores the status area. Do not wait on the simulator
            # status-bar service before testing our app.
            print("Installing Ochre Reach", flush=True)
            sim("install", phone, str(app), timeout=60)
            print("Launching Ochre Reach", flush=True)
            sim("launch", phone, "com.intrepion.ochrereach", timeout=60)
            png = str(root / "frame.png")
            for _ in range(8):
                time.sleep(2)
                sim("io", phone, "screenshot", png, timeout=12)
                if run(sampler, png, check=False).returncode == 0:
                    return
            raise RuntimeError("iOS did not show the expected terrain and sky")
        finally:
            sim("shutdown", phone, check=False)
            sim("delete", phone)


if __name__ == "__main__":
    if sys.platform != "darwin" or len(sys.argv) != 2:
        sys.exit("Usage on macOS: python3 scripts/verify-ios-render.py path/to/OchreReach.app")
    verify(pathlib.Path(sys.argv[1]).resolve(strict=True))
