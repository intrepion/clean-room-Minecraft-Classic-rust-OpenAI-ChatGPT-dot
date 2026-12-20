"""Launch the exact bundle on a throwaway iPhone simulator and sample its frame."""
import json
import pathlib
import subprocess
import sys
import tempfile
import time


from ios_simulator import pick_device, run, sim

def verify_shader_bundle(app):
    library = app / "Island.metallib"
    if not library.is_file() or library.stat().st_size == 0:
        raise RuntimeError("iOS bundle lacks a nonempty Island.metallib")
    if (app / "Island.metal").exists():
        raise RuntimeError("iOS bundle should not ship Metal source")
    print("iOS shader bundle: compiled library present; no Metal source", flush=True)


def verify_frame(phone, png, sampler):
    for attempt in range(1, 9):
        time.sleep(2)
        # Do not feed a partial or previous capture to the sampler.
        png.unlink(missing_ok=True)
        try:
            sim("io", phone, "screenshot", str(png), timeout=12)
        except subprocess.TimeoutExpired:
            print(f"iOS frame capture timed out ({attempt}/8); no pixels checked", flush=True)
            continue
        if run(sampler, str(png), check=False).returncode == 0:
            return
    raise RuntimeError("iOS did not show the expected terrain and sky")


def verify(app):
    verify_shader_bundle(app)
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
            # Hosted simulators sometimes take longer than a minute to install.
            sim("install", phone, str(app), timeout=105)
            print("Launching Ochre Reach", flush=True)
            sim("launch", phone, "com.intrepion.ochrereach", timeout=90)
            verify_frame(phone, root / "frame.png", sampler)
        finally:
            sim("shutdown", phone, check=False)
            sim("delete", phone)


if __name__ == "__main__":
    if sys.platform != "darwin" or len(sys.argv) != 2:
        sys.exit("Usage on macOS: python3 scripts/verify-ios-render.py path/to/OchreReach.app")
    verify(pathlib.Path(sys.argv[1]).resolve(strict=True))
