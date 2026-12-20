"""Bounded first-frame probe for the unmodified desktop release executable."""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile

MARKER = "desktop smoke: presented one frame"


def first_frame(command, backend, *, timeout=25):
    with tempfile.TemporaryDirectory(prefix="ochre-first-frame-") as work:
        env = {
            **os.environ,
            "WGPU_BACKEND": backend,
            "HOME": work,
            "LOCALAPPDATA": work,
            "XDG_DATA_HOME": work,
        }
        try:
            run = subprocess.run(
                [*command, "--smoke"],
                cwd=work,
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                errors="replace",
                timeout=timeout,
                check=False,
            )
        except subprocess.TimeoutExpired:
            return False, "Timed out waiting for the desktop process to exit."
        if run.returncode:
            return False, f"Desktop exited with status {run.returncode}.\n{run.stdout}"
        # A compositor can queue another redraw before the event loop exits.
        # Require a complete marker line, but do not treat two frames as zero.
        if MARKER not in run.stdout.splitlines():
            return False, f"Missing first-frame marker.\n{run.stdout}"
        if list(Path(work).rglob("island.save")):
            return False, "The read-only smoke unexpectedly wrote a world save."
        return True, "The game presented a frame and exited without saving."


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("backend", choices=("dx12", "metal"))
    parser.add_argument("game", type=Path)
    args = parser.parse_args()
    try:
        ok, detail = first_frame([str(args.game.resolve(strict=True))], args.backend)
    except OSError as error:
        ok, detail = False, f"Could not launch the desktop executable: {error}"
    result = f"{args.backend.upper()}: {'PASS' if ok else 'NOT VERIFIED'}"
    print(f"{result}\n{detail}")
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with Path(summary).open("a", encoding="utf-8") as out:
            print(f"### Hosted Ochre Reach first frame ({result})", file=out)
            print("\nTest scope: first surface frame only, not physical GPU, input or save lifecycle.", file=out)
    return int(not ok)


if __name__ == "__main__":
    raise SystemExit(main())
