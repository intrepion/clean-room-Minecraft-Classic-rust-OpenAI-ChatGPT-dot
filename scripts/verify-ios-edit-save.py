"""Tap the production buttons in a disposable simulator and compare exact saves."""
import json
import os
import pathlib
import plistlib
import shutil
import subprocess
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


def save_location(phone):
    container = pathlib.Path(sim("get_app_container", phone, BUNDLE, "data",
                                 capture=True, timeout=90).stdout.strip())
    if f"/Devices/{phone}/data/Containers/Data/Application/" not in str(container):
        raise RuntimeError("Unexpected data path for the isolated simulator")
    return container / SAVE_PATH


def describe_save(actual, expected):
    if actual == b"":
        return "save missing or empty"
    if len(actual) != len(expected):
        return f"save size {len(actual)}, expected {len(expected)}"
    offset = next((i for i, pair in enumerate(zip(actual, expected)) if pair[0] != pair[1]), None)
    if offset is None:
        return "all bytes match"
    if offset < 28:
        return f"first difference in snapshot header at byte {offset}"
    i = offset - 28
    return (f"first difference at voxel ({i % 48}, {i // 2304}, {(i // 48) % 48}): "
            f"found {actual[offset]}, expected {expected[offset]}")


def revision_of(fd):
    stat = os.fstat(fd)
    return stat.st_ino, stat.st_mtime_ns


def poll_save(phone, initial_path, expected, fixture_before, phase, *, after_revision=None):
    target = expected.read_bytes()
    save = save_location(phone)
    changed_container = save != initial_path
    stop = time.monotonic() + 15
    actual = b""
    while time.monotonic() < stop:
        try:
            with save.open("rb") as data:
                actual = data.read(len(target) + 1)
                revision = revision_of(data.fileno()) if after_revision is not None else None
            if actual == target and (after_revision is None or revision != after_revision):
                print(f"{phase}: all {len(target)} save bytes matched", flush=True)
                return save
        except FileNotFoundError:
            pass
        time.sleep(0.25)
    if actual == target and after_revision is not None:
        detail = "matching bytes were already on disk; no fresh autosave observed"
    else:
        detail = "matches the untouched starting fixture" if actual == fixture_before else describe_save(actual, target)
    raise RuntimeError(f"{phase}: {detail} (data container changed: {changed_container})")


def run_phase(phone, test_run, root, test):
    run("xcodebuild", "test-without-building", "-xctestrun", str(test_run),
        "-destination", f"platform=iOS Simulator,id={phone}", "-destination-timeout", "45",
        "-parallel-testing-enabled", "NO", "-only-testing", f"{SUITE}/{SUITE}/{test}",
        "-resultBundlePath", str(root / f"{test}.xcresult"), timeout=225)


def remove_phone(phone):
    # Deletion is still attempted if CoreSimulator does not answer shutdown.
    try:
        sim("shutdown", phone, check=False, timeout=20)
    except subprocess.TimeoutExpired:
        print("Simulator shutdown timed out; attempting deletion", file=sys.stderr)
    sim("delete", phone, timeout=30)


def verify_restore_confirmation(phone, test_run, root, save, fixtures, before):
    # Use persistent app support, not tmp, which the simulator may purge.
    fixture_name = "ochre-restore-fixture.ocr"
    fixture = save.with_name(fixture_name)
    expected = fixtures / "replaced.save"
    incoming = expected.read_bytes()
    broken = (fixtures / "broken.save").read_bytes()
    if len({before, broken, incoming}) != 3:
        raise RuntimeError("Restore probe requires three distinct worlds")
    with fixture.open("xb") as output:
        output.write(incoming)

    run_phase(phone, test_run, root, "testCancelRestoreKeepsLiveEdit")
    save = poll_save(phone, save, fixtures / "broken.save", before, "Cancel preserved unsaved edit")
    sim("terminate", phone, BUNDLE, check=False)

    run_phase(phone, test_run, root, "testConfirmRestoreReplacesIsland")
    save = poll_save(phone, save, expected, before, "Replace installed the selected world")
    sim("terminate", phone, BUNDLE, check=False)
    with save.open("rb") as source:
        before_relaunch = revision_of(source.fileno())

    run_phase(phone, test_run, root, "testRelaunchRestoredIsland")
    save = poll_save(phone, save, expected, before, "Relaunch autosaved the restored world",
                     after_revision=before_relaunch)
    if save.with_name(fixture_name).read_bytes() != incoming:
        raise RuntimeError("The selected fixture was modified")
    print("Restore probe: all three states checked, input fixture unchanged; Files provider not exercised.",
          flush=True)


def verify(app, restore_confirmation=False):
    info = plistlib.loads((app / "Info.plist").read_bytes())
    binary = info.get("CFBundleExecutable")
    if info.get("CFBundleIdentifier") != BUNDLE or binary != "OchreReach":
        raise RuntimeError("Supply the Ochre Reach simulator bundle")
    if (info.get("OchreRestoreProbe") is True) != restore_confirmation:
        raise RuntimeError("Match --restore-confirmation to an OCHRE_IOS_RESTORE_PROBE=1 build")
    catalog = json.loads(sim("list", "runtimes", "-j", capture=True, timeout=75).stdout)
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
        phone = sim("create", name, device, runtime, capture=True, timeout=75).stdout.strip()
        failed = True
        try:
            print("Booting the isolated iPhone simulator", flush=True)
            sim("boot", phone, timeout=75)
            sim("bootstatus", phone, "-b", timeout=165)
            sim("install", phone, str(exact), timeout=105)
            print("Installed the verified app; resolving its save container", flush=True)
            save = save_location(phone)
            save.parent.mkdir(parents=True, exist_ok=True)
            with save.open("xb") as output:
                output.write(before)

            if restore_confirmation:
                verify_restore_confirmation(phone, test_run, root, save, fixtures, before)
            else:
                print("Seeded the exact fixture; starting Break and Home", flush=True)
                run_phase(phone, test_run, root, "testBreakAndBackground")
                save = poll_save(phone, save, fixtures / "broken.save", before, "Break then Home")
                # XCTest may terminate the target itself during teardown.
                sim("terminate", phone, BUNDLE, check=False)

                run_phase(phone, test_run, root, "testPlaceAfterRelaunch")
                poll_save(phone, save, fixtures / "replaced.save", before, "Relaunch, Place then Home")
            failed = False
        finally:
            try:
                remove_phone(phone)
            except (subprocess.TimeoutExpired, subprocess.CalledProcessError) as error:
                if not failed:
                    raise
                print(f"Simulator cleanup also failed: {error}", file=sys.stderr)


if __name__ == "__main__":
    args = sys.argv[1:]
    restore_confirmation = args[:1] == ["--restore-confirmation"]
    if restore_confirmation:
        args = args[1:]
    if sys.platform != "darwin" or len(args) != 1:
        sys.exit("Usage on macOS: python3 scripts/verify-ios-edit-save.py "
                 "[--restore-confirmation] path/to/OchreReach.app")
    verify(pathlib.Path(args[0]).resolve(strict=True), restore_confirmation)
