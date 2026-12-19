"""Tap the production buttons in a disposable simulator and compare exact saves."""
import json
import pathlib
import plistlib
import shutil
import sys
import tempfile
import time
import uuid

from ios_simulator import pick_device, run, sim

ROOT = pathlib.Path(__file__).resolve().parent.parent
BUNDLE = "com.intrepion.ochrereach"
SUITE = "LifecycleUITests"
SAVE_PATH = pathlib.Path("Library/Application Support/Ochre Reach/island.save")


def exactly_one(items, description):
    matches = list(items)
    if len(matches) != 1:
        raise RuntimeError(f"Expected one {description}, found {len(matches)}")
    return matches[0]


def build_test_runner(root, app, binary):
    derived = root / "xcode"
    project = ROOT / "clients/ios/UITests/Lifecycle.xcodeproj"
    run("xcodebuild", "build-for-testing", "-project", str(project),
        "-scheme", "Lifecycle", "-destination", "generic/platform=iOS Simulator",
        "-derivedDataPath", str(derived), "-quiet", timeout=140)
    products = derived / "Build/Products"
    test_run = exactly_one(products.glob("*.xctestrun"), "Xcode test run file")
    placeholder = exactly_one(products.glob("*/LifecycleTarget.app"), "test target bundle")
    # Scope the swap to a newly generated product. Do not change any supplied app.
    shutil.rmtree(placeholder)
    run("ditto", str(app), str(placeholder))
    if (placeholder / binary).read_bytes() != (app / binary).read_bytes():
        raise RuntimeError("The test target differs from the supplied executable")
    return test_run, placeholder


def poll_save(save, expected, phase):
    target = expected.read_bytes()
    stop = time.monotonic() + 15
    while time.monotonic() < stop:
        try:
            if save.stat().st_size == len(target) and save.read_bytes() == target:
                print(f"{phase}: all {len(target)} save bytes matched", flush=True)
                return
        except FileNotFoundError:
            pass
        time.sleep(0.25)
    raise RuntimeError(f"{phase} did not produce the expected save")


def run_phase(phone, test_run, root, test):
    run("xcodebuild", "test-without-building", "-xctestrun", str(test_run),
        "-destination", f"platform=iOS Simulator,id={phone}", "-destination-timeout", "45",
        "-parallel-testing-enabled", "NO", "-only-testing", f"{SUITE}/{SUITE}/{test}",
        "-resultBundlePath", str(root / f"{test}.xcresult"), timeout=190)


def verify(app):
    info = plistlib.loads((app / "Info.plist").read_bytes())
    binary = info.get("CFBundleExecutable")
    if info.get("CFBundleIdentifier") != BUNDLE or binary != "OchreReach":
        raise RuntimeError("Supply the Ochre Reach simulator bundle")
    catalog = json.loads(sim("list", "runtimes", "-j", capture=True).stdout)
    runtime, device = pick_device(catalog)
    with tempfile.TemporaryDirectory(prefix="ochre-ios-lifecycle-") as folder:
        root = pathlib.Path(folder)
        fixtures = root / "fixtures"
        fixtures.mkdir()
        run("bash", str(ROOT / "scripts/verify-swift-binding.sh"), "--edit-save-fixture",
            str(fixtures), timeout=180)
        before = (fixtures / "before.save").read_bytes()
        if len(before) != 55_324 or before[:4] != b"OCR1":
            raise RuntimeError("The host did not produce a valid fixture")
        for phase in ("broken", "replaced"):
            if (fixtures / f"{phase}.save").stat().st_size != len(before):
                raise RuntimeError(f"Wrong fixture size: {phase}")
        test_run, exact = build_test_runner(root, app, binary)
        name = f"Ochre Reach lifecycle {uuid.uuid4()}"
        phone = sim("create", name, device, runtime, capture=True).stdout.strip()
        try:
            sim("boot", phone)
            sim("bootstatus", phone, "-b", timeout=165)
            sim("install", phone, str(exact), timeout=105)
            container = sim("get_app_container", phone, BUNDLE, "data", capture=True).stdout.strip()
            if not container or f"/Devices/{phone}/data/Containers/Data/Application/" not in container:
                raise RuntimeError("Unexpected data path; refusing to write any fixture")
            save = pathlib.Path(container) / SAVE_PATH
            save.parent.mkdir(parents=True, exist_ok=True)
            with save.open("xb") as output:
                output.write(before)

            run_phase(phone, test_run, root, "testBreakAndBackground")
            poll_save(save, fixtures / "broken.save", "Break then Home")
            # XCTest may terminate the target itself during teardown.
            sim("terminate", phone, BUNDLE, check=False)

            run_phase(phone, test_run, root, "testPlaceAfterRelaunch")
            poll_save(save, fixtures / "replaced.save", "Relaunch, Place then Home")
        finally:
            sim("shutdown", phone, check=False)
            sim("delete", phone)


if __name__ == "__main__":
    if sys.platform != "darwin" or len(sys.argv) != 2:
        sys.exit("Usage on macOS: python3 scripts/verify-ios-edit-save.py path/to/OchreReach.app")
    verify(pathlib.Path(sys.argv[1]).resolve(strict=True))
