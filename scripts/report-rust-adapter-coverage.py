"""Report native Rust line coverage for each platform adapter separately."""
from pathlib import Path
import json
import os
import subprocess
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


def report(work):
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
    env.update(RUSTFLAGS="-C instrument-coverage", CARGO_TARGET_DIR=str(work / "target"),
               CARGO_PROFILE_TEST_DEBUG="0", CARGO_INCREMENTAL="0",
               LLVM_PROFILE_FILE=str(work / "build-%m-%p.profraw"))
    cargo_args = [option for name in COMPONENTS.values() for option in ("-p", name)]
    jobs = checked(["cargo", "test", "--locked", "--no-run", "--message-format=json", *cargo_args],
                   env=env)
    binaries = sorted({result["executable"] for line in jobs.splitlines() if line.startswith("{")
                       for result in (json.loads(line),)
                       if result.get("reason") == "compiler-artifact"
                       and result.get("executable") and result.get("profile", {}).get("test")})
    if not binaries:
        raise RuntimeError("No native test binaries found")
    for i, binary in enumerate(binaries):
        env["LLVM_PROFILE_FILE"] = str(work / f"suite-{i}-%m-%p.profraw")
        # Run compiled tests, not production games. Save stdout for diagnostics only.
        try:
            checked([binary], env=env)
        except subprocess.CalledProcessError as err:
            raise RuntimeError(f"Instrumented tests failed: {binary}\n{err.stdout}") from err

    raw = sorted(work.glob("suite-*.profraw"))
    if any(not list(work.glob(f"suite-{i}-*.profraw")) for i in range(len(binaries))):
        raise RuntimeError("Not every native suite emitted coverage")
    profile = work / "merged.profdata"
    checked([profdata, "merge", "-sparse", *raw, "-o", profile])
    objects = [item for binary in binaries[1:] for item in ("-object", binary)]
    output = json.loads(checked([cov, "export", "-summary-only", f"-instr-profile={profile}",
                                 binaries[0], *objects]))
    files = [file for unit in output["data"] for file in unit["files"]]
    return {
        "compiler": rust[0], "host": host, "test_executables": len(binaries),
        "scope": "Native default-feature tests and authored crates/*/src only; lines, not branches",
        "lines": {part: owned_lines(files, ROOT / "crates" / part / "src")
                  for part in COMPONENTS},
    }


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="ochre-adapter-cov-") as folder:
        print(json.dumps(report(Path(folder)), indent=2))
