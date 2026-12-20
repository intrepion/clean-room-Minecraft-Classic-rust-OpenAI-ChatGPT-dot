"""Exercise native backup commands against the browser-parity replay."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import os
from pathlib import Path
import struct
import subprocess
import sys
from threading import Barrier
from tempfile import TemporaryDirectory

# Same 600-tick snapshot verified byte-for-byte by verify-replay.mjs.
FIXTURE_SHA256 = "1e2e8a88f00f297f9877395e73e07ea7f4180c97569364a6dd15d533c75df101"


def verify(game, replay):
    with TemporaryDirectory(prefix="ochre-backup-") as work:
        root = Path(work)
        save_home = root / "profile with spaces"
        env = {**os.environ, **dict.fromkeys(("HOME", "LOCALAPPDATA", "XDG_DATA_HOME"), str(save_home))}
        if sys.platform == "darwin":
            save_home /= "Library/Application Support"
        slot = save_home / "Ochre Reach/island.save"
        fixture, invalid, output = (root / name for name in ("replay world.ocr", "truncated.ocr", "export world.ocr"))

        def invoke(exe, *args, profile_env=env):
            return subprocess.run(
                [str(exe), *map(str, args)], cwd=root, env=profile_env,
                stdin=subprocess.DEVNULL, capture_output=True, timeout=10,
            )

        def run(exe, *args, expect_success=True):
            result = invoke(exe, *args)
            if (result.returncode == 0) != expect_success:
                message = (result.stdout + result.stderr).decode(errors="replace").strip()
                raise RuntimeError(f"{exe.name} {args[0]}: unexpected status {result.returncode}: {message}")
            return result.stdout

        expected = run(replay, "--bytes")
        if sha256(expected).hexdigest() != FIXTURE_SHA256:
            raise RuntimeError("Native replay does not match the verified browser snapshot")
        fixture.write_bytes(expected)
        invalid.write_bytes(expected[:-1])

        run(game, "--restore-backup", invalid, expect_success=False)
        if slot.exists():
            raise RuntimeError("Invalid restore created a world save")
        run(game, "--restore-backup", fixture)
        # A different, otherwise valid yaw exposes accidental overwrite even
        # if an implementation returns a failure after replacing the old slot.
        replacement = root / "replacement.ocr"
        rotated = bytearray(expected)
        yaw, = struct.unpack_from("<i", rotated, 20)
        struct.pack_into("<i", rotated, 20, (yaw + 1) % 4096)
        replacement.write_bytes(rotated)
        run(game, "--restore-backup", replacement, expect_success=False)
        run(game, "--export-backup", output)
        if slot.read_bytes() != expected or output.read_bytes() != expected or fixture.read_bytes() != expected:
            raise RuntimeError("Restore/export changed the exact replay snapshot")

        sentinel = b"do not replace this export"
        output.write_bytes(sentinel)
        run(game, "--export-backup", output, expect_success=False)
        if output.read_bytes() != sentinel or slot.read_bytes() != expected:
            raise RuntimeError("Export collision changed an existing file")
        # Use two real processes so their destination checks and temporary
        # file publication can overlap, as if two shells restored together.
        with ThreadPoolExecutor(max_workers=2) as pool:
            for i in range(4):
                profile = root / f"concurrent profile {i}"
                profile_env = {**env, **dict.fromkeys(
                    ("HOME", "LOCALAPPDATA", "XDG_DATA_HOME"), str(profile)
                )}
                normal = profile / "Library/Application Support" if sys.platform == "darwin" else profile
                concurrent_slot = normal / "Ochre Reach/island.save"
                ready = Barrier(2, timeout=5)

                def concurrent_restore(source):
                    ready.wait()
                    return invoke(game, "--restore-backup", source, profile_env=profile_env)

                sources = (fixture, replacement)
                jobs = [pool.submit(concurrent_restore, source) for source in sources]
                results = [job.result() for job in jobs]
                winners = [k for k, result in enumerate(results) if result.returncode == 0]
                if len(winners) != 1:
                    raise RuntimeError("Expected exactly one successful concurrent restore")
                winner = winners[0]
                if b"already exists" not in results[1 - winner].stderr.lower():
                    raise RuntimeError("Losing restore did not report an existing destination")
                if concurrent_slot.read_bytes() != sources[winner].read_bytes():
                    raise RuntimeError("Concurrent restore did not preserve the winning snapshot")
                if list(concurrent_slot.parent.iterdir()) != [concurrent_slot]:
                    raise RuntimeError("Concurrent restores left temporary files")
        if fixture.read_bytes() != expected or replacement.read_bytes() != rotated:
            raise RuntimeError("Concurrent restores changed a source backup")
        print("PASS: concurrent restore published exactly one intact save per attempt, with no temporary files.")
        return len(expected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("game", type=Path)
    parser.add_argument("replay", type=Path)
    args = parser.parse_args()
    try:
        size = verify(args.game.resolve(strict=True), args.replay.resolve(strict=True))
        message = (
            f"PASS: restored and exported all {size:,} bytes of the browser-parity snapshot; "
            "invalid restore and existing destinations rejected."
        )
        code = 0
    except (OSError, RuntimeError, subprocess.TimeoutExpired) as e:
        print(e)
        message = "NOT VERIFIED: native desktop backup parity. See the job log."
        code = 1
    print(message)
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with Path(summary).open("a", encoding="utf-8") as out:
            print(f"### Native desktop backup parity\n\n{message}\n", file=out)
    return code


if __name__ == "__main__":
    raise SystemExit(main())
