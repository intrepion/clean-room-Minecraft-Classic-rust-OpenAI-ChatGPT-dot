"""Linux lab launcher, called by smoke-desktop-linux.sh after the warm-up."""
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import resource
import statistics
import subprocess
import sys
import time


def summary(values):
    ordered = sorted(values)
    return {
        "median": statistics.median(ordered),
        "p95": ordered[math.ceil(0.95 * len(ordered)) - 1],
    }


def launch(game, count, *, hardware_gl=False):
    rows = []
    adapter = None
    flag = "--smoke-hardware-gl" if hardware_gl else "--smoke"
    marker = b"desktop hardware GL adapter: "
    data_directory = Path(os.environ["XDG_DATA_HOME"])
    for _ in range(count):
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        start_ns = time.perf_counter_ns()
        run = subprocess.run([game, flag], capture_output=True, timeout=20)
        elapsed_ms = (time.perf_counter_ns() - start_ns) / 1e6
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        if run.returncode or b"desktop smoke: presented one frame" not in run.stdout.splitlines():
            sys.stderr.buffer.write(run.stdout + run.stderr)
            raise RuntimeError("Desktop did not present a frame and exit cleanly")
        if hardware_gl:
            tags = [line[len(marker):].decode() for line in run.stdout.splitlines()
                    if line.startswith(marker)]
            if len(tags) != 1 or not tags[0].strip():
                raise RuntimeError("No verified hardware GL adapter for launch")
            if adapter is not None and tags[0] != adapter:
                raise RuntimeError("Hardware GL adapter changed between launches")
            adapter = tags[0]
        if next(data_directory.iterdir(), None) is not None:
            raise RuntimeError("Smoke unexpectedly wrote to the game data directory")
        rows.append({
            "launch_present_exit_ms": elapsed_ms,
            "user_cpu_ms": (after.ru_utime - before.ru_utime) * 1000,
            "system_cpu_ms": (after.ru_stime - before.ru_stime) * 1000,
        })
    renderer = "hardware GL" if hardware_gl else "software GL"
    return {
        "workload": f"one frame, then exit; {renderer} on isolated headless Wayland",
        "hardware_gl_adapter": adapter,
        "platform": platform.system(),
        "architecture": platform.machine(),
        "kernel": platform.release(),
        "binary_bytes": Path(game).stat().st_size,
        "binary_sha256": hashlib.sha256(Path(game).read_bytes()).hexdigest(),
        "max_child_rss_kib": after.ru_maxrss,
        "samples": rows,
        "summary": {key: summary([row[key] for row in rows]) for key in rows[0]},
    }


if __name__ == "__main__":
    if sys.platform != "linux":
        sys.exit("The launch report requires Linux for RSS units.")
    game, iterations, *mode = sys.argv[1:]
    if mode not in ([], ["--hardware-gl"]):
        sys.exit("Unknown launch report mode.")
    count = int(iterations)
    if not 1 <= count <= 30:
        sys.exit("Use 1–30 measured launches.")
    print(json.dumps(launch(game, count, hardware_gl=bool(mode)), indent=2, allow_nan=False))
