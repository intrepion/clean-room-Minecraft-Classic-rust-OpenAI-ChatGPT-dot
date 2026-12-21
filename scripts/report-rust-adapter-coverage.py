"""Report native Rust line coverage for each platform adapter separately."""
import argparse
from pathlib import Path
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
COMPONENTS = {
    "browser": "island-browser",
    "desktop": "ochre-desktop",
    "mobile": "ochre-mobile",
    "server": "ochre-server",
}


def checked(args, *, env=None):
    return subprocess.run(args, cwd=ROOT, env=env, text=True,
                          stdout=subprocess.PIPE, check=True, timeout=360).stdout


def owned_lines(files, root):
    root = root.resolve()
    counts = {"covered": 0, "count": 0}
    for entry in files:
        path = ROOT / entry["filename"]
        if path.is_file() and path.resolve().is_relative_to(root):
            lines = entry["summary"]["lines"]
            for key in counts:
                counts[key] += lines[key]
    if not counts["count"]:
        raise RuntimeError(f"No instrumented authored lines under {root}")
    return counts


def export_coverage(profile, profdata, cov, raw, binaries, format_args):
    checked([profdata, "merge", "-sparse", *raw, "-o", profile])
    objects = [item for binary in binaries[1:] for item in ("-object", binary)]
    return checked([cov, "export", *format_args, f"-instr-profile={profile}", binaries[0], *objects])


def desktop_lcov(output):
    root = ROOT / "crates" / "desktop" / "src"
    files = {}
    lines = None
    for row in output.splitlines():
        if row.startswith("SF:"):
            source = (ROOT / row[3:]).resolve()
            lines = files.setdefault(source.name, {}) if source.parent == root else None
        elif row.startswith("DA:") and lines is not None:
            line, count = map(int, row[3:].split(",")[:2])
            lines[line] = lines.get(line, False) or count > 0
        elif row == "end_of_record":
            lines = None
    return files


def union_line_hits(*profiles):
    combined = {}
    for profile in profiles:
        for name, lines in profile.items():
            target = combined.setdefault(name, {})
            for line, hit in lines.items():
                target[line] = target.get(line, False) or hit
    return combined


def combine_desktop_lines(unit, smoke):
    # Compare source lines, not function hashes: the bin and test binaries
    # may have different cfg(test) bodies and Cargo feature unification.
    combined = union_line_hits(unit, smoke)
    return {
        "lines": {
            "covered": sum(sum(lines.values()) for lines in combined.values()),
            "count": sum(map(len, combined.values())),
        },
        "additional_covered_lines": {
            name: sum(hit and not unit.get(name, {}).get(line, False)
                      for line, hit in combined[name].items())
            for name in sorted(combined)
        },
    }


def instrumented_desktop(work, env):
    # This instrumented build is not the uninstrumented release benchmark.
    env["LLVM_PROFILE_FILE"] = str(work / "build-%m-%p.profraw")
    built = checked(["cargo", "build", "--locked", "--profile", "test", "-p", COMPONENTS["desktop"],
                     "--message-format=json"], env=env)
    binary, = [entry["executable"] for line in built.splitlines() if line.startswith("{")
               for entry in (json.loads(line),) if entry.get("reason") == "compiler-artifact"
               and entry.get("executable") and entry.get("target", {}).get("name") == COMPONENTS["desktop"]]
    return binary


def desktop_smoke_profiles(work, env, binary, *, label, options, expected):
    env["LLVM_PROFILE_FILE"] = str(work / f"{label}-%m-%p.profraw")
    output = checked([ROOT / "scripts" / "smoke-desktop-linux.sh", *options, binary], env=env)
    profiles = sorted(work.glob(f"{label}-*.profraw"))
    if expected not in output.splitlines() or not profiles:
        raise RuntimeError(f"Desktop {label} did not present and emit a profile")
    return profiles


def verify_focus_profiles(output, profiles):
    receipts = re.findall(r"^desktop coverage closed game PIDs: ([1-9]\d*) ([1-9]\d*) ([1-9]\d*)$",
                          output, flags=re.MULTILINE)
    if len(receipts) != 1 or len(set(receipts[0])) != 3:
        raise RuntimeError("Expected three distinct cleanly exited game processes")
    expected = {f"focus-{pid}.profraw" for pid in receipts[0]}
    if len(profiles) != len(expected) or {path.name for path in profiles} != expected:
        raise RuntimeError("Interactive coverage profiles did not match the three game processes")


def focus_profiles(work, env, binary):
    # %p lets us match profiles to the exact games, not the compositor or helpers.
    probe_env = {**env, "LLVM_PROFILE_FILE": str(work / "focus-%p.profraw"),
                 "OCHRE_DESKTOP_COVERAGE": "1"}
    output = checked([ROOT / "scripts" / "smoke-desktop-linux.sh", "--focus-input", binary],
                     env=probe_env)
    markers = (
        "desktop focus input: movement, focus pause, held-key clearing, fresh movement passed",
        "desktop keyboard building: all five keys placed their exact material; the final edit survived reopening",
    )
    if any(output.splitlines().count(marker) != 1 for marker in markers):
        raise RuntimeError("Interactive desktop verification did not finish")
    profiles = sorted(work.glob("focus-*.profraw"))
    verify_focus_profiles(output, profiles)
    return profiles


def native_server_executable(artifacts):
    executables = {
        artifact["executable"] for artifact in artifacts
        if artifact.get("executable")
        and artifact.get("target", {}).get("name") == COMPONENTS["server"]
        and artifact.get("target", {}).get("kind") == ["bin"]
        and artifact.get("profile", {}).get("test") is False
    }
    if len(executables) != 1:
        raise RuntimeError("Expected one instrumented server executable, not a test harness")
    return executables.pop()


def server_startup_coverage(work, profdata, cov, artifacts):
    profiles = sorted(work.glob("startup-*.profraw"))
    if len(profiles) != 7 or not all(profile.stat().st_size for profile in profiles):
        raise RuntimeError("Expected one profile for each of seven rejected server startups")
    binary = native_server_executable(artifacts)
    summary = json.loads(export_coverage(work / "startup.profdata", profdata, cov, profiles,
                                         [binary], ["-summary-only"]))
    main = (ROOT / "crates" / "server" / "src" / "main.rs").resolve()
    lines, = [entry["summary"]["lines"] for data in summary["data"] for entry in data["files"]
              if (ROOT / entry["filename"]).resolve() == main]
    if not lines["covered"]:
        raise RuntimeError("No measured server executable startup lines")
    return {
        "scope": "Server main.rs only; seven naturally exiting startup errors, not the serving loop",
        "processes": len(profiles),
        "lines": {key: lines[key] for key in ("covered", "count")},
    }


def report(work, desktop_smoke=False, desktop_resize=False, desktop_input=False, server_startup=False):
    desktop_resize = desktop_resize or desktop_input
    if desktop_smoke or desktop_resize:
        required = ["sway", "swaymsg", "timeout"]
        if desktop_resize:
            required.append("jq")
        if desktop_input:
            required.extend(("foot", "cc", "pkg-config"))
        if sys.platform != "linux" or not all(shutil.which(tool) for tool in required):
            raise RuntimeError(f"Desktop smoke coverage requires Linux and {', '.join(required)}")
    sysroot = Path(checked(["rustc", "--print", "sysroot"]).strip())
    rust = checked(["rustc", "-vV"]).splitlines()
    host = next(line.removeprefix("host: ") for line in rust if line.startswith("host: "))
    tools = sysroot / "lib" / "rustlib" / host / "bin"
    suffix = ".exe" if os.name == "nt" else ""
    profdata, cov = [tools / f"{name}{suffix}" for name in ("llvm-profdata", "llvm-cov")]
    if not profdata.is_file() or not cov.is_file():
        raise RuntimeError("The pinned Rust toolchain needs its matching llvm-tools-preview component")

    env = os.environ.copy()
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)
    env.pop("OCHRE_SERVER_STARTUP_PROFILE_DIR", None)
    env.update(RUSTFLAGS="-C instrument-coverage", CARGO_TARGET_DIR=str(work / "target"),
               CARGO_PROFILE_TEST_DEBUG="0", CARGO_INCREMENTAL="0",
               LLVM_PROFILE_FILE=str(work / "build-%m-%p.profraw"))
    cargo_args = [option for name in COMPONENTS.values() for option in ("-p", name)]
    jobs = checked(["cargo", "test", "--locked", "--no-run", "--message-format=json", *cargo_args],
                   env=env)
    artifacts = [result for line in jobs.splitlines() if line.startswith("{")
                 for result in (json.loads(line),) if result.get("reason") == "compiler-artifact"]
    binaries = sorted({result["executable"] for result in artifacts
                       if result.get("executable") and result.get("profile", {}).get("test")})
    if not binaries:
        raise RuntimeError("No native test binaries found")
    for i, binary in enumerate(binaries):
        env["LLVM_PROFILE_FILE"] = str(work / f"suite-{i}-%m-%p.profraw")
        # Run compiled tests, not production games. Save stdout for diagnostics only.
        try:
            suite_env = {**env, "OCHRE_SERVER_STARTUP_PROFILE_DIR": str(work)} if server_startup else env
            checked([binary], env=suite_env)
        except subprocess.CalledProcessError as err:
            raise RuntimeError(f"Instrumented tests failed: {binary}\n{err.stdout}") from err

    raw = sorted(work.glob("suite-*.profraw"))
    if any(not list(work.glob(f"suite-{i}-*.profraw")) for i in range(len(binaries))):
        raise RuntimeError("Not every native suite emitted coverage")
    summary = json.loads(export_coverage(work / "tests.profdata", profdata, cov, raw, binaries,
                                         ["-summary-only"]))
    files = [file for unit in summary["data"] for file in unit["files"]]
    results = {
        "compiler": rust[0], "host": host, "test_executables": len(binaries),
        "scope": "Native default-feature tests and authored crates/*/src only; lines, not branches",
        "lines": {part: owned_lines(files, ROOT / "crates" / part / "src")
                  for part in COMPONENTS},
    }
    if server_startup:
        results["server_startup_rejections"] = server_startup_coverage(work, profdata, cov, artifacts)
    if desktop_smoke or desktop_resize:
        unit = desktop_lcov(export_coverage(work / "tests.profdata", profdata, cov, raw,
                                            binaries, ["-format=lcov"]))
        measured = {"covered": sum(sum(v.values()) for v in unit.values()),
                    "count": sum(map(len, unit.values()))}
        if not measured["count"]:
            raise RuntimeError("No authored desktop test coverage")
        binary = instrumented_desktop(work, env)
        first_frame_profiles = desktop_smoke_profiles(
            work, env, binary, label="first-frame", options=[],
            expected="desktop smoke: presented one frame")
        smoke = desktop_lcov(export_coverage(work / "frame.profdata", profdata, cov,
                                             first_frame_profiles, [binary], ["-format=lcov"]))
        if not smoke:
            raise RuntimeError("No authored desktop frame coverage")
        results["desktop_tests_plus_first_frame"] = {
            "scope": "LCOV source-line union; private Linux software GL, one frame and clean exit",
            "test_lines": measured,
            **combine_desktop_lines(unit, smoke),
        }
        if desktop_resize:
            profiles = desktop_smoke_profiles(
                work, env, binary, label="resize", options=["--resize"],
                expected="desktop resize smoke: presented 640x400 and 1024x640")
            resize = desktop_lcov(export_coverage(work / "resize.profdata", profdata, cov, profiles,
                                                  [binary], ["-format=lcov"]))
            if not resize:
                raise RuntimeError("No authored desktop resize coverage")
            results["desktop_tests_plus_first_frame_and_resize"] = {
                "scope": "LCOV source-line union; private Linux software GL, first frame and two resizes",
                **combine_desktop_lines(union_line_hits(unit, smoke), resize),
            }
        if desktop_input:
            interactive = desktop_lcov(export_coverage(
                work / "focus.profdata", profdata, cov, focus_profiles(work, env, binary),
                [binary], ["-format=lcov"]))
            if not interactive:
                raise RuntimeError("No authored desktop interactive coverage")
            results["desktop_tests_plus_first_frame_resize_and_input"] = {
                "scope": "LCOV source-line union; private Linux software GL and virtual keyboard",
                "interactive_game_processes": 3,
                **combine_desktop_lines(union_line_hits(unit, smoke, resize), interactive),
            }
    return results



if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop-smoke", action="store_true",
                        help="also measure a private Linux software-GL first frame")
    parser.add_argument("--desktop-resize", action="store_true",
                        help="include the first-frame report plus a private two-size redraw run (requires jq)")
    parser.add_argument("--desktop-input", action="store_true",
                        help="include startup, resize, and a private focus/build/reopen run")
    parser.add_argument("--server-startup", action="store_true",
                        help="also measure the actual server executable under rejected startup cases")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="ochre-adapter-cov-") as folder:
        print(json.dumps(report(Path(folder), desktop_smoke=args.desktop_smoke,
                                desktop_resize=args.desktop_resize, desktop_input=args.desktop_input,
                                server_startup=args.server_startup), indent=2))
