"""Verify that selected save regressions fail the expected tests."""
import io
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MUTATIONS = (
    ("slot update is silently ignored", "lib.rs",
     "ON CONFLICT(slot) DO UPDATE SET snapshot = excluded.snapshot",
     "ON CONFLICT(slot) DO NOTHING", "saves_are_exact_and_can_replace_one_slot"),
    ("busy save is reported as an internal error", "rpc.rs",
     'ConnectError::resource_exhausted("save store is busy; retry")',
     "unavailable()", "rpc::tests::overlapping_save_returns_busy_and_retry_persists_exact_bytes"),
    ("stopping the waiter releases the slot early", "rpc.rs",
     "        tokio::task::spawn_blocking(move || {\n            let _lease = lease;",
     "        let _lease = lease;\n        tokio::task::spawn_blocking(move || {",
     "rpc::tests::dropping_the_waiter_does_not_release_the_write_or_lose_the_save"),
)


def test(root, name=None):
    command = ["cargo", "test", "--locked", "-p", "ochre-server"]
    if name is not None:
        command += [name, "--", "--exact"]
    env = {**os.environ, "CARGO_TARGET_DIR": str(root / "target"), "CARGO_INCREMENTAL": "0",
           "CARGO_TERM_COLOR": "never"}
    return subprocess.run(command, cwd=root, capture_output=True, text=True, env=env, timeout=180)


def report():
    with tempfile.TemporaryDirectory(prefix="ochre-save-mutants-") as folder:
        root = Path(folder)
        archive = subprocess.check_output(
            ["git", "archive", "HEAD", "Cargo.toml", "Cargo.lock", "crates"], cwd=ROOT, timeout=15)
        with tarfile.open(fileobj=io.BytesIO(archive)) as bundle:
            bundle.extractall(root, filter="data")
        baseline = test(root)
        if baseline.returncode or "test result: ok." not in baseline.stdout:
            raise RuntimeError(f"Unmodified save-server tests failed:\n{baseline.stdout}{baseline.stderr}")

        detected = 0
        for label, filename, original, replacement, expected_test in MUTATIONS:
            path = root / "crates" / "server" / "src" / filename
            source = path.read_text(encoding="utf-8")
            if source.count(original) != 1:
                raise RuntimeError(f"Expected exactly one mutation site for {label!r}")
            try:
                path.write_text(source.replace(original, replacement, 1), encoding="utf-8")
                outcome = test(root, expected_test)
            finally:
                path.write_text(source, encoding="utf-8")
            if (outcome.returncode == 101 and "test result: FAILED." in outcome.stdout
                    and f"test {expected_test} ... FAILED" in outcome.stdout.splitlines()):
                print(f"detected: {label} ({expected_test})", flush=True)
                detected += 1
            elif outcome.returncode == 0 and f"test {expected_test} ... ok" in outcome.stdout.splitlines():
                print(f"survived: {label}", flush=True)
            else:
                raise RuntimeError(f"Unverified result for {label!r}:\n{outcome.stdout}{outcome.stderr}")
        print(f"{detected}/{len(MUTATIONS)} curated save regressions detected; not general mutation coverage.")
        return detected


if __name__ == "__main__":
    raise SystemExit(int(report() != len(MUTATIONS)))
