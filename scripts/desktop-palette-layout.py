"""Validate visible material swatches from only the private game window."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def inspect(socket, pid, directory):
    socket = Path(socket)
    runtime = directory / "run"
    display = os.environ.get("WAYLAND_DISPLAY", "")
    if (socket.parent != runtime or not socket.is_socket()
            or os.environ.get("XDG_RUNTIME_DIR") != str(runtime)
            or not display.startswith("wayland-") or Path(display).name != display
            or not (runtime / display).is_socket() or "WAYLAND_SOCKET" in os.environ):
        raise RuntimeError("Expected only the private compositor sockets")

    def sway(*args):
        return json.loads(subprocess.check_output(
            ["swaymsg", "-s", socket, *args], timeout=3))

    def view():
        pending = [sway("-t", "get_tree")]
        found = []
        while pending:
            node = pending.pop()
            pending.extend(node["nodes"] + node["floating_nodes"])
            if node.get("pid") == pid and (node.get("name") or "").startswith("Ochre Reach | "):
                found.append(node)
        if len(found) > 1:
            raise RuntimeError("Expected only one test-owned game window")
        return found[0] if found else None

    def await_value(probe, description):
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            if value := probe():
                return value
            time.sleep(0.05)
        raise RuntimeError(f"Did not observe {description}")

    con = await_value(view, "test-owned game window")["id"]
    # Opaque center fills (sRGB bytes when the surface uses an sRGB format).
    colors = [(215, 151, 97), (222, 184, 149), (237, 231, 209),
              (173, 142, 105), (101, 196, 197)]
    with subprocess.Popen([directory / "keyboard", runtime / display],
                          stdin=subprocess.PIPE) as keyboard:
        try:
            await_value(lambda: any(node.get("type") == "keyboard" for node in sway("-t", "get_inputs")),
                        "private virtual keyboard")
            await_value(lambda: (n := view()) and n["id"] == con and n["focused"],
                        "test-owned window focus before resuming")
            keyboard.stdin.write(b"r")
            keyboard.stdin.flush()
            for width, height in ((640, 400), (180, 160)):
                if not all(reply["success"] for reply in sway(f"[con_id={con}] resize set {width} {height}")):
                    raise RuntimeError("Could not resize the test-owned game window")

                def palette_fits(selected):
                    node = view()
                    if not node or node["id"] != con or not node["focused"]:
                        return None
                    rect = node["rect"]
                    if (rect["width"], rect["height"]) != (width, height):
                        return None
                    x, y = rect["x"], rect["y"] + height - 34
                    if not (0 <= x <= 1280-width and 0 <= y < 720):
                        raise RuntimeError("Test crop falls outside the private output")
                    ppm = subprocess.check_output(
                        ["grim", "-s", "1", "-g", f"{x},{y} {width}x1", "-t", "ppm", "-"],
                        timeout=3)
                    header = f"P6\n{width} 1\n255\n".encode()
                    if not ppm.startswith(header) or len(ppm) != len(header) + 3*width:
                        raise RuntimeError("Unexpected swatch crop format")
                    row = ppm[len(header):]
                    scale = min(1.0, width / 222.0)
                    highlights = []
                    for i, rgb in enumerate(colors):
                        center = width / 2 + (i-2) * 42 * scale
                        for dx in (-10, 0, 10):
                            j = 3 * int(center + dx * scale)
                            sample = row[j:j+3]
                            if len(sample) != 3 or any(abs(a-b) > 3 for a, b in zip(sample, rgb, strict=True)):
                                return None
                        # The backing border is 38 px wide; the fill ends at 15 px.
                        j = 3 * int(center + 17 * scale)
                        r, g, b = row[j:j+3]
                        if r >= 250 and 238 <= g <= 245 and 210 <= b <= 221:
                            highlights.append(i)
                    return highlights == [selected]

                await_value(lambda: palette_fits(0), f"initial palette and highlight at {width}x{height}")
                for slot in (2, 3, 4, 5, 1):
                    await_value(lambda: (n := view()) and n["id"] == con and n["focused"],
                                "test-owned window focus before sending a key")
                    keyboard.stdin.write(str(slot).encode("ascii"))
                    keyboard.stdin.flush()
                    await_value(lambda: palette_fits(slot - 1),
                                f"only swatch {slot} highlighted at {width}x{height}")
                print(f"desktop palette layout: five visible swatches and correct selection at {width}x{height}",
                      flush=True)
        finally:
            keyboard.stdin.close()
            try:
                status = keyboard.wait(timeout=3)
            except subprocess.TimeoutExpired:
                keyboard.kill()
                raise
        if status:
            raise RuntimeError("Private virtual keyboard exited unsuccessfully")


if __name__ == "__main__":
    inspect(sys.argv[1], int(sys.argv[2]), Path(sys.argv[3]))
