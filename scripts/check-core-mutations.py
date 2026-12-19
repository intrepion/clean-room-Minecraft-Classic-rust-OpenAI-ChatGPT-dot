"""Report whether core tests detect specific plausible gameplay regressions."""
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "crates/core/src/lib.rs"
MUTATIONS = (
    ("forward input is reversed", "(ahead * c - side * s) * speed / S",
     "(-ahead * c - side * s) * speed / S"),
    ("jump impulse is removed", "self.vy = 169;", "self.vy = 0;"),
    ("ground layer can be broken", "Edit::Break if target[1] > 0", "Edit::Break if target[1] >= 0"),
    ("blocked placement leaves a voxel behind", "self.voxels[i] = old;",
     "let _ = old;"),
    ("unknown block IDs can load", "data[28..].iter().any(|&v| v > 6)",
     "data[28..].iter().any(|&v| v > 7)"),
    ("shared faces leak into the mesh", "if neighbor != 0 && (neighbor != 6 || b == 6) {",
     "if neighbor == 0 && b == 6 {"),
    ("the mesh buffer appends without clearing", "        out.clear();\n",
     "        // Leave previous vertices in the buffer.\n"),
)


def compile_and_test(root, source):
    candidate = root / "core.rs"
    exe = root / ("island-mutation-tests.exe" if os.name == "nt" else "island-mutation-tests")
    candidate.write_text(source, encoding="utf-8")
    subprocess.run(
        ("rustc", "--edition=2024", "--test", str(candidate), "-o", str(exe)),
        cwd=ROOT, capture_output=True, text=True, check=True, timeout=30,
    )
    return subprocess.run(
        (str(exe), "--test-threads=1"), cwd=root,
        capture_output=True, text=True, timeout=15,
    )


def report(source):
    detected = 0
    with tempfile.TemporaryDirectory(prefix="ochre-core-mutants-") as folder:
        root = Path(folder)
        baseline = compile_and_test(root, source)
        if baseline.returncode or "test result: ok." not in baseline.stdout:
            raise RuntimeError(f"Baseline tests did not pass:\n{baseline.stdout}{baseline.stderr}")
        for name, old, new in MUTATIONS:
            if source.count(old) != 1:
                raise RuntimeError(f"Update the mutation target for {name!r}")
            outcome = compile_and_test(root, source.replace(old, new, 1))
            if outcome.returncode == 101 and "test result: FAILED." in outcome.stdout:
                caught = [line.removeprefix("test ").removesuffix(" ... FAILED")
                          for line in outcome.stdout.splitlines()
                          if line.startswith("test ") and line.endswith(" ... FAILED")]
                if not caught:
                    raise RuntimeError(f"{name!r} had no named failing test: {outcome.stdout}")
                detected += 1
                print(f"detected: {name} ({caught[0]})", flush=True)
            elif outcome.returncode == 0 and "test result: ok." in outcome.stdout:
                print(f"survived: {name}", flush=True)
            else:
                raise RuntimeError(f"Unexpected result for {name!r}:\n{outcome.stdout}{outcome.stderr}")
    print(f"{detected}/{len(MUTATIONS)} curated mutations detected; not general mutation coverage.")
    return detected


if __name__ == "__main__":
    try:
        count = report(SOURCE.read_text(encoding="utf-8"))
    except subprocess.CalledProcessError as err:
        raise SystemExit(f"Could not compile a test candidate:\n{err.stderr}") from err
    raise SystemExit(int(count != len(MUTATIONS)))
