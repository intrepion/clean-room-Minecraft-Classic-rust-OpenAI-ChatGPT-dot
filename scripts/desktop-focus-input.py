"""Drive two test-owned windows in smoke-desktop-linux.sh's private compositor."""
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import time


def wait_for(probe, label, timeout=5):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = probe()
        if result is not None:
            return result
        time.sleep(0.02)
    raise RuntimeError(f"Did not observe {label}")


def main(game, socket, work):
    if Path(socket).parent != work / "run" or os.environ.get("XDG_DATA_HOME") != str(work / "data"):
        raise RuntimeError("Need the smoke harness's private compositor and data directory")

    def sway(*args):
        return json.loads(subprocess.check_output(["swaymsg", "-s", socket, *args], timeout=2))

    def views(tree):
        yield tree
        for key in ("nodes", "floating_nodes"):
            for child in tree.get(key, []):
                yield from views(child)

    def exact_window(pid, title):
        matches = [n for n in views(sway("-t", "get_tree"))
                   if n.get("pid") == pid and (n.get("name") or "").startswith(title)]
        if len(matches) > 1:
            raise RuntimeError(f"Multiple windows for test process {pid}")
        return matches[0]["id"] if matches else None

    def focus(node):
        if not all(r["success"] for r in sway(f"[con_id={node}] focus")):
            raise RuntimeError("Could not focus test window")
        wait_for(lambda: next((True for n in views(sway("-t", "get_tree"))
                               if n["id"] == node and n.get("focused")), None), "test window focus")

    processes = []
    position = None
    save = work / "data/Ochre Reach/island.save"

    def read_position(label):
        nonlocal position

        def snapshot():
            try:
                with save.open("rb") as f:
                    contents = f.read()
                    st = os.fstat(f.fileno())
            except FileNotFoundError:
                return None
            revision = st.st_ino, st.st_mtime_ns
            if revision == position:
                return None
            if len(contents) != 55324 or contents[:4] != b"OCR1":
                raise RuntimeError("Unexpected smoke-test world format")
            x, _, z = struct.unpack_from("<iii", contents, 4)
            return revision, (x, z)

        position, coords = wait_for(snapshot, label)
        return coords

    def launch(*args):
        with (work / ("game.log" if args[0] == game else "input-helper.log")).open("ab") as log:
            proc = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=log, stderr=log)
        processes.append(proc)
        return proc

    try:
        other = launch("foot", "--title=Ochre QA focus target", "sleep", "25")
        other_id = wait_for(lambda: exact_window(other.pid, "Ochre QA focus target"), "helper window")
        keyboard_socket = work / "run" / os.environ["WAYLAND_DISPLAY"]
        if keyboard_socket.parent != work / "run" or not keyboard_socket.is_socket():
            raise RuntimeError("Missing private Wayland socket")
        keys = subprocess.Popen([work / "keyboard", keyboard_socket], stdin=subprocess.PIPE)
        processes.append(keys)
        # Wayland exposes the seat's keyboard capability before the game maps.
        wait_for(lambda: next((True for device in sway("-t", "get_inputs")
                               if device.get("type") == "keyboard"), None), "private keyboard")
        app = launch(game)
        app_id = wait_for(lambda: exact_window(app.pid, "Ochre Reach | "), "game window")
        focus(app_id)

        def send(commands):
            keys.stdin.write(commands.encode("ascii"))
            keys.stdin.flush()

        send("s")
        initial = read_position("initial F5 save")
        send("rw")
        time.sleep(0.4)
        send("s")
        moving = read_position("movement before focus loss")
        if moving == initial:
            raise RuntimeError("W did not move the player before focus loss")

        # Keep W down through both real compositor focus transitions.
        focus(other_id)
        focus(app_id)
        send("d")
        time.sleep(0.25)
        send("Ds")
        paused = read_position("F5 after fresh D while still paused")
        # W may have moved for a few extra frames before the compositor switched.
        # D is perpendicular to W at the original spawn angle.
        if paused[0] != moving[0]:
            raise RuntimeError("Focus return accepted D movement without resuming")
        send("r")
        time.sleep(0.35)
        send("s")
        resumed = read_position("F5 after resuming with W held")
        if resumed != paused:
            raise RuntimeError("Held movement leaked across focus loss/resume")
        send("Ww")
        time.sleep(0.4)
        send("Ws")
        fresh = read_position("F5 after releasing and pressing W")
        if fresh == resumed:
            raise RuntimeError("Fresh movement did not resume")
        time.sleep(0.25)
        send("s")
        if read_position("F5 after fresh W was released") != fresh:
            raise RuntimeError("Movement continued after releasing W")
        keys.stdin.close()
        if keys.wait(timeout=3):
            raise RuntimeError("Virtual keyboard exited unsuccessfully")
        print("desktop focus input: movement, focus pause, held-key clearing, fresh movement passed")
    finally:
        for proc in reversed(processes):
            if proc.poll() is None:
                proc.terminate()
            try:
                proc.wait(timeout=2)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], Path(sys.argv[3]))
