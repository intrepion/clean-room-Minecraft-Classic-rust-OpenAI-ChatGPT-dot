"""Small shared helpers for app-only iPhone simulator tests."""
import re
import subprocess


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
