"""Drive test-owned windows in smoke-desktop-linux.sh's private compositor."""
import json
import os
import random
import re
import statistics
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


def measure(send, log, *, hardware_gl=False):
    def readings():
        return log.read_text().splitlines()

    ready = wait_for(lambda: next((line for line in readings()
                                   if line.startswith("desktop input timing: ready ")), None),
                     "timing-mode first frame")
    adapter = None
    if hardware_gl:
        marker = "desktop hardware GL adapter: "
        tags = [line[len(marker):] for line in readings() if line.startswith(marker)]
        if len(tags) != 1 or not tags[0].strip():
            raise RuntimeError("No verified hardware GL adapter for the timing run")
        adapter = tags[0]
    backend = "hardware" if hardware_gl else "software"
    send("r")
    time.sleep(0.35)
    warmup, measured = 5, 24
    samples = []
    missed = 0
    rng = random.Random(87)
    for index in range(warmup + measured):
        time.sleep(rng.uniform(0.045, 0.078))
        press = "w" if index % 2 == 0 else "b"
        send(press)
        try:
            def submitted():
                lines = [int(line.split()[-1]) for line in readings()
                         if line.startswith("desktop input timing: sample_ns ")]
                if len(lines) > len(samples) + 1:
                    raise RuntimeError("More than one redraw sample for a single press")
                return lines[-1] if len(lines) == len(samples) + 1 else None
            samples.append(wait_for(submitted, "movement-bearing redraw", timeout=1))
        except RuntimeError:
            missed += 1
            break  # Never match a late redraw to the next physical press.
        finally:
            send(press.upper())
    measured_ns = samples[warmup:]
    report = {
        "workload": f"wayland-app-accept-to-moving-frame-submit-{backend}-gl",
        "surface": ready.split()[-1],
        "warmup_completed": min(warmup, len(samples)),
        "requested_samples": measured,
        "samples_ns": measured_ns,
        "missed": missed,
    }
    if hardware_gl:
        report["hardware_gl_adapter"] = adapter
    if len(measured_ns) == measured:
        report["p50_ns"] = statistics.median(measured_ns)
        report["p95_ns"] = sorted(measured_ns)[(95 * measured + 99) // 100 - 1]
    print(json.dumps(report))
    if len(measured_ns) != measured:
        raise RuntimeError("Timing run incomplete; no percentile summary")


def cpu_ticks(stat_line):
    # Fields 14–15 follow the last ')' in comm; child CPU is excluded.
    rest = stat_line.rsplit(")", 1)[1].split()
    return int(rest[11]) + int(rest[12])


def process_memory(status):
    # Linux reports these process counters in KiB (labelled kB).
    fields = {}
    for key in ("VmRSS", "VmHWM"):
        matches = re.findall(rf"^{key}:[ \t]*([0-9]+)[ \t]+kB$", status, re.MULTILINE)
        if len(matches) != 1 or int(matches[0]) <= 0:
            raise RuntimeError(f"Missing or invalid {key} for the game process")
        fields[key] = int(matches[0])
    return {"rss_kib": fields["VmRSS"], "lifetime_peak_rss_kib": fields["VmHWM"]}


def attached_buffers(log):
    return len(re.findall(rb"wl_surface[@#][0-9]+\.attach\(wl_buffer[@#][0-9]+,", log))


def drm_engine_counters(fdinfos):
    # A process can hold multiple descriptors for the same DRM client.
    clients = {}
    for info in fdinfos:
        fields = dict(line.split(":", 1) for line in info.splitlines() if ":" in line)
        driver = fields.get("drm-driver", "").strip()
        client = fields.get("drm-client-id", "").strip()
        if not driver or not client.isdecimal():
            continue
        for key, value in fields.items():
            if key.startswith("drm-engine-") and re.fullmatch(r"\s*[0-9]+ ns\s*", value):
                identity = driver, client, key.removeprefix("drm-engine-")
                clients[identity] = max(clients.get(identity, 0), int(value.split()[0]))
    if not clients:
        raise RuntimeError("No per-client DRM engine nanosecond counters on the game render node")
    return clients


def drm_engine_delta(before, after):
    if before.keys() != after.keys():
        raise RuntimeError("DRM clients or engines changed during sampling")
    totals = {}
    for identity, previous in before.items():
        elapsed = after[identity] - previous
        if elapsed < 0:
            raise RuntimeError("DRM engine counter went backward")
        engine = identity[-1]
        totals[engine] = totals.get(engine, 0) + elapsed
    return totals


def read_game_drm(pid, node):
    proc = Path(f"/proc/{pid}")
    snapshots = []
    for fd in (proc / "fd").iterdir():
        try:
            if os.readlink(fd) == node:
                snapshots.append((proc / "fdinfo" / fd.name).read_text())
        except FileNotFoundError:
            # The game can close an unrelated or duplicate descriptor.
            continue
    return drm_engine_counters(snapshots)


def alternating_walk(send, sleep=time.sleep):
    # Reverse in place instead of running into a world boundary.
    send("w")
    for _ in range(10):
        sleep(0.5)
        send("Wb")
        sleep(0.5)
        send("Bw")
    sleep(0.5)
    send("W")


def sample_resources(app, work, *, trace=False, log=None, gpu_node=None):
    proc = Path(f"/proc/{app.pid}")

    def counter():
        if app.poll() is not None:
            raise RuntimeError("Desktop exited during the pause probe")
        if trace:
            return attached_buffers(log.read_bytes()), None
        cpu = cpu_ticks((proc / "stat").read_text())
        return cpu, read_game_drm(app.pid, gpu_node) if gpu_node else None

    before, drm_before = counter()
    started = time.monotonic_ns()
    work()
    elapsed = time.monotonic_ns() - started
    after, drm_after = counter()
    delta = after - before
    if delta < 0:
        raise RuntimeError("Game activity counter went backward")
    if trace:
        return {"wall_ns": elapsed, "non_null_buffer_attachments": delta}
    hz = os.sysconf("SC_CLK_TCK")
    report = {"wall_ns": elapsed, "process_cpu_ticks": delta, "ticks_per_second": hz,
              "percent_of_one_cpu": 100 * delta * 1e9 / hz / elapsed,
              **process_memory((proc / "status").read_text())}
    if gpu_node:
        report["game_drm_engine_ns"] = drm_engine_delta(drm_before, drm_after)
        report["drm_driver"] = sorted({identity[0] for identity in drm_before})
    return report


def pause_probe(app, send, log, read_position, *, trace, gpu_node=None, sustained=False):
    send("s")
    initial = read_position("save before resuming")
    if trace:
        wait_for(lambda: attached_buffers(log.read_bytes()) or None, "initial game buffer")
    if sustained:
        send("r")
        time.sleep(0.35)
        moving = sample_resources(app, lambda: alternating_walk(send), trace=trace, log=log, gpu_node=gpu_node)
    else:
        send("rw")
        moving = sample_resources(app, lambda: time.sleep(1.0), trace=trace, log=log, gpu_node=gpu_node)
    send("s")
    before_pause = read_position("save while moving")
    if before_pause == initial:
        raise RuntimeError("Could not move after resuming")
    if trace:
        before_panel = attached_buffers(log.read_bytes())
    send("es")
    paused_at = read_position("save after Escape")
    if trace:
        wait_for(lambda: attached_buffers(log.read_bytes()) > before_panel or None, "pause panel buffer")
    time.sleep(0.35)
    paused = sample_resources(app, lambda: time.sleep(5.0), trace=trace, log=log, gpu_node=gpu_node)
    send("s")
    if read_position("save after steady pause") != paused_at:
        raise RuntimeError("Player moved while the app was paused")
    send("Wrw")
    time.sleep(0.25)
    send("Ws")
    if read_position("save after resuming again") == paused_at:
        raise RuntimeError("Fresh movement failed after the pause interval")
    if gpu_node and not any(moving["game_drm_engine_ns"].values()):
        raise RuntimeError("Moving workload did not increment GPU engine counters")
    renderer = "hardware GL" if gpu_node else "software GL"
    motion = "21 alternating half-second W/S legs" if sustained else "one second of W movement"
    print(json.dumps({
        "workload": f"moving versus focused escape pause on isolated {renderer} Wayland",
        "movement_sequence": motion,
        "wayland_client_debug": trace,
        "moving": moving,
        "paused": paused,
    }))
    if trace and (not moving["non_null_buffer_attachments"] or paused["non_null_buffer_attachments"]):
        raise RuntimeError("Expected active attachments and no steady paused attachments")


def game_commit_intervals(setup, trace):
    # Map the titled xdg_toplevel back to its wl_surface. Other surfaces may
    # commit buffers for decoration and must not contribute to game cadence.
    outgoing = b" -> "
    surfaces = dict(re.findall(
        rb" -> xdg_wm_base[@#][0-9]+\.get_xdg_surface\(new id xdg_surface[@#]([0-9]+), wl_surface[@#]([0-9]+)\)", setup))
    toplevels = dict((top, xdg) for xdg, top in re.findall(
        rb" -> xdg_surface[@#]([0-9]+)\.get_toplevel\(new id xdg_toplevel[@#]([0-9]+)\)", setup))
    titled = set(re.findall(rb' -> xdg_toplevel[@#]([0-9]+)\.set_title\("Ochre Reach \| ', setup))
    if len(titled) != 1 or not all(toplevels.get(top) in surfaces for top in titled):
        raise RuntimeError("Expected a single game surface in the Wayland trace")
    surface = surfaces[toplevels[titled.pop()]]
    requests = re.compile(rb"^\[ *([0-9:.]+)\].*" + outgoing + rb"wl_surface[@#]" +
                          surface + rb"\.(attach|commit)\(([^)]*)\)$")
    day_us = 86_400_000_000
    previous = None
    pending = False
    intervals = []
    for line in trace.splitlines():
        match = requests.fullmatch(line)
        if not match:
            continue
        stamp, request, args = match.groups()
        if request == b"attach":
            pending = bool(re.match(rb"wl_buffer[@#][0-9]+,", args))
            continue
        if not pending:
            continue
        pending = False
        integer, frac = stamp.split(b".", 1)
        fields = [int(part) for part in integer.split(b":")]
        if len(fields) == 3 and len(frac) == 6:
            hours, minutes, seconds = fields
            stamp_us = (3600 * hours + 60 * minutes + seconds) * 1_000_000 + int(frac)
            midnight = previous is not None and previous > day_us - 1_000_000 and stamp_us < 1_000_000
        elif len(fields) == 1 and len(frac) == 3:
            stamp_us = fields[0] * 1000 + int(frac)
            midnight = False
        else:
            raise RuntimeError("Unrecognized Wayland commit timestamps")
        if previous is not None:
            elapsed = stamp_us - previous + (day_us if midnight else 0)
            if elapsed <= 0:
                raise RuntimeError("Wayland commit timestamps did not advance")
            intervals.append(elapsed)
        previous = stamp_us
    return intervals


def frame_pacing(app, send, log, read_position, node):
    send("s")
    initial = read_position("save before the movement run")
    wait_for(lambda: attached_buffers(log.read_bytes()) or None, "initial game buffer")
    send("rw")
    time.sleep(0.35)
    gpu_before = read_game_drm(app.pid, node)
    start = log.stat().st_size
    start_ns = time.monotonic_ns()
    time.sleep(2.5)
    end = log.stat().st_size
    wall_ns = time.monotonic_ns() - start_ns
    gpu_after = read_game_drm(app.pid, node)
    send("Ws")
    if read_position("save after the movement run") == initial:
        raise RuntimeError("Player did not move during frame pacing workload")
    gpu = drm_engine_delta(gpu_before, gpu_after)
    if not any(gpu.values()):
        raise RuntimeError("No game GPU activity on the selected render node")
    log_bytes = log.read_bytes()
    sample = log_bytes[start:end]
    # Never count an incomplete request at either sampling boundary.
    if start and log_bytes[start-1:start] != b"\n":
        sample = sample.partition(b"\n")[2]
    if not sample.endswith(b"\n"):
        sample = sample.rpartition(b"\n")[0]
    intervals = game_commit_intervals(log_bytes[:start], sample)
    if len(intervals) < 30:
        raise RuntimeError("Too few Wayland game-buffer intervals to summarize")
    ordered = sorted(intervals)
    print(json.dumps({
        "workload": "held W, private hardware GL Wayland, client protocol trace",
        "sample_wall_ns": wall_ns,
        "intervals": len(intervals),
        "p50_us": statistics.median(intervals),
        "p95_us": ordered[(95 * len(ordered) + 99) // 100 - 1],
        "p99_us": ordered[(99 * len(ordered) + 99) // 100 - 1],
        "max_us": ordered[-1],
        "game_drm_engine_ns": gpu,
    }))


def alternating_edits(send, sleep=time.sleep):
    for _ in range(20):
        send("c")
        sleep(0.25)
        send("p")
        sleep(0.25)
    send("c")
    sleep(0.25)


def removed_voxel(before, after):
    changes = [(i, a, b) for i, (a, b) in enumerate(zip(before, after, strict=True)) if a != b]
    if len(changes) != 1 or changes[0][1] not in range(1, 7) or changes[0][2] != 0:
        raise RuntimeError("Expected exactly one solid voxel to be removed")
    return changes[0][0]


def main(mode, game, socket, work):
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
    closed_game_pids = []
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

    def launch(*args, env=None):
        with (work / ("game.log" if args[0] == game else "input-helper.log")).open("ab") as log:
            proc = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=env)
        processes.append(proc)
        return proc

    try:
        if mode == "focus":
            other = launch("foot", "--title=Ochre QA focus target", "sleep", "25")
            other_id = wait_for(lambda: exact_window(other.pid, "Ochre QA focus target"), "helper window")
        keyboard_socket = work / "run" / os.environ["WAYLAND_DISPLAY"]
        if keyboard_socket.parent != work / "run" or not keyboard_socket.is_socket():
            raise RuntimeError("Missing private Wayland socket")
        helper_args = [work / "keyboard", keyboard_socket]
        if mode in ("save-lifecycle", "hardware-gl-edit-report"):
            helper_args.append("--pointer")
        keys = subprocess.Popen(helper_args, stdin=subprocess.PIPE)
        processes.append(keys)
        # Wayland exposes the seat's keyboard capability before the game maps.
        needed = {"keyboard", "pointer"} if mode in ("save-lifecycle", "hardware-gl-edit-report") else {"keyboard"}
        wait_for(lambda: needed.issubset(d.get("type") for d in sway("-t", "get_inputs")),
                 "private input devices")
        def send(commands):
            keys.stdin.write(commands.encode("ascii"))
            keys.stdin.flush()

        def finish_keyboard():
            keys.stdin.close()
            if keys.wait(timeout=3):
                raise RuntimeError("Virtual keyboard exited unsuccessfully")

        def open_game(*args, env):
            app = launch(game, *args, env=env)
            app_id = wait_for(lambda: exact_window(app.pid, "Ochre Reach | "), "game window")
            focus(app_id)
            return app, app_id

        def close_game(app):
            node = exact_window(app.pid, "Ochre Reach | ")
            if node is None or not all(r["success"] for r in sway(f"[con_id={node}] kill")):
                raise RuntimeError("Could not close test-owned game window")
            if app.wait(timeout=5):
                raise RuntimeError("Game did not exit successfully after window close")
            closed_game_pids.append(app.pid)

        timing_flags = {"timing": "--input-timing", "hardware-timing": "--hardware-gl-input-timing"}
        game_env = {k: v for k, v in os.environ.items() if k != "WAYLAND_DEBUG"}
        def fullscreen_game(*args):
            app, node = open_game(*args, env=game_env)
            if not all(r["success"] for r in sway(f"[con_id={node}] fullscreen enable")):
                raise RuntimeError("Could not fullscreen the test game on the private output")
            expect_fullscreen(app, node)
            return app, node

        def expect_fullscreen(app, node):
            if exact_window(app.pid, "Ochre Reach | ") != node:
                raise RuntimeError("The original test window is no longer present")
            wait_for(lambda: any(n["id"] == node and n.get("focused")
                                 and n["rect"] == {"x": 0, "y": 0, "width": 1280, "height": 720}
                                 for n in views(sway("-t", "get_tree"))) or None, "exact fullscreen test window")

        def read_label(app, node, left, top, columns):
            # Read only the 5x5 lettering at 2x from the verified private window.
            expect_fullscreen(app, node)
            width = columns * 12
            ppm = subprocess.check_output(["grim", "-s", "1", "-g", f"{left},{top} {width}x10",
                                           "-t", "ppm", "-"], timeout=3)
            header = re.match(rb"P6\s+" + str(width).encode() + rb"\s+10\s+255\n", ppm)
            if not header or len(ppm) - header.end() != width * 10 * 3:
                raise RuntimeError("Unexpected private pause-label crop")
            glyphs = []
            for column in range(columns):
                mask = 0
                for y in range(5):
                    for x in range(5):
                        offset = header.end() + ((2*y+1)*width + column*12 + 2*x+1)*3
                        red, green, blue = ppm[offset:offset+3]
                        mask = (mask << 1) | int(red >= 190 and green >= 130 and blue >= 100)
                glyphs.append(mask)
            return tuple(glyphs)

        # Independent expected raster of the labels, not read from the executable.
        glyphs = dict(zip(" ABCDEFIKLMNOPRSTUVW78", [
            0, 0x0e8fe31, 0x1e8fa3e, 0x0f8420f, 0x1e8c63e, 0x1f87a1f, 0x1f87a10,
            0x1151084, 0x12a6292, 0x108421f, 0x11dd631, 0x11cd671, 0x0e8c62e,
            0x1e8fa10, 0x1e8fa51, 0x0f8383e, 0x1f21084, 0x118c62e, 0x118c544, 0x118d771,
            0x1f08884, 0x0e8ba2e,
        ], strict=True))

        def label_mask(label, columns):
            return tuple(glyphs[char] for char in label.ljust(columns))

        def expect_label(app, node, label, left, top, columns):
            expected = label_mask(label, columns)
            wait_for(lambda: (read_label(app, node, left, top, columns) == expected) or None,
                     f"rendered {label or 'empty'} pause label")

        if mode == "mouse-sensitivity":
            def expect(label):
                expect_label(app, node, label, 658, 390, 6)

            pref = save.with_name("mouse-sensitivity")
            app, node = fullscreen_game()
            expect("NORMAL")
            if pref.exists():
                raise RuntimeError("Opening a fresh profile unexpectedly wrote a preference")
            send("s")
            read_position("baseline world snapshot")
            original_world = save.read_bytes()
            for label, value in (("FAST", b"2"), ("SLOW", b"0"), ("NORMAL", b"1"), ("FAST", b"2")):
                send("6")
                expect(label)
                wait_for(lambda: (pref.exists() and pref.read_bytes() == value) or None, f"saved {label} sensitivity")
                if save.read_bytes() != original_world:
                    raise RuntimeError("Selecting sensitivity changed the world save")
            close_game(app)
            app, node = fullscreen_game()
            expect("FAST")
            if pref.read_bytes() != b"2" or save.read_bytes() != original_world:
                raise RuntimeError("Reopening changed the preference or world bytes")
            close_game(app)
            finish_keyboard()
            print("Desktop mouse sensitivity: F6 rendered all three labels, Fast survived reopening, and the world bytes stayed identical.")
            return
        if mode == "hardware-gl-edit-report":
            app, _ = open_game(env=game_env)
            close_game(app)
            aim = bytearray(save.read_bytes())
            if len(aim) != 55324 or aim[:4] != b"OCR1":
                raise RuntimeError("Unexpected edit workload save format")
            struct.pack_into("<i", aim, 24, -645)
            save.write_bytes(aim)
            read_position("staged fixture before first F5")
            app, _ = open_game(env=game_env)
            send("m")
            time.sleep(0.15)
            send("r")
            time.sleep(0.35)

            def snapshot(label):
                send("s")
                read_position(label)
                return save.read_bytes()[28:]

            send("c")
            time.sleep(0.5)
            broken = snapshot("warm-up break")
            index = removed_voxel(aim[28:], broken)
            send("p")
            time.sleep(0.5)
            prepared = snapshot("warm-up placement")
            expected = bytearray(broken)
            expected[index] = 1  # Default desktop material: Ochre.
            if prepared != expected:
                raise RuntimeError("Warm-up placement did not restore the same voxel")
            time.sleep(0.35)
            node = os.environ["OCHRE_DRM_RENDER_NODE"]
            report = sample_resources(app, lambda: alternating_edits(send), gpu_node=node)
            if snapshot("timed edit result") != broken:
                raise RuntimeError("Timed sequence did not finish on the verified broken voxel")
            if not any(report["game_drm_engine_ns"].values()):
                raise RuntimeError("Edit workload did not increment GPU engine counters")
            close_game(app)
            finish_keyboard()
            print(json.dumps({"workload": "stationary hardware GL block editing",
                              "break_inputs": 21, "place_inputs": 20,
                              "interval_s": 0.25, "resources": report}))
            return

        if mode == "live-backup":
            app, _ = open_game(env=game_env)
            close_game(app)
            aimed = bytearray(save.read_bytes())
            struct.pack_into("<i", aimed, 24, -750)
            save.write_bytes(aimed)
            backups = save.parent / "backups"

            app, node = fullscreen_game()

            def backup_label(text):
                expect_label(app, node, text, 562, 412, 13)

            backup_label("F7 BACKUP")
            previous_save = save.with_name("previous-island.save")
            save.rename(previous_save)
            save.mkdir()  # Force rename to fail without depending on user privileges.
            send("s")
            expect_label(app, node, "SAVE FAILED", 574, 24, 11)
            send("8")  # F8 cannot discard after only a failed manual save.
            backup_label("F7 BACKUP")
            if not save.is_dir() or list(save.iterdir()) or previous_save.read_bytes() != aimed:
                raise RuntimeError("Failed F5 save altered the destination or prior save")
            save.rmdir()
            previous_save.rename(save)
            before_retry = save.stat().st_ino
            send("s")
            wait_for(lambda: read_label(app, node, 574, 24, 11) != label_mask("SAVE FAILED", 11) or None,
                     "save warning to clear after F5 retry")
            if save.stat().st_ino == before_retry or save.read_bytes() != aimed:
                raise RuntimeError("F5 retry did not rewrite the exact paused island")
            send("rfe7")
            backup_label("BACKUP SAVED")
            first, = wait_for(lambda: list(backups.glob("*.ocr")) or None, "first completed backup")
            edited = first.read_bytes()
            if len(edited) != len(aimed) or edited[:4] != b"OCR1":
                raise RuntimeError("Invalid backup format")
            delta = [(a, b) for a, b in zip(aimed[28:], edited[28:], strict=True) if a != b]
            if len(delta) != 1 or delta[0][0] not in range(1, 6) or delta[0][1] != 0:
                raise RuntimeError("Backup did not capture the unsaved one-block edit")
            send("7")
            copies = wait_for(lambda: paths if len(paths := list(backups.glob("*.ocr"))) == 2
                              else None, "second completed backup")
            if any(path.read_bytes() != edited for path in copies) or save.read_bytes() != aimed:
                raise RuntimeError("Repeated export lost edits or touched the autosave")
            archived = backups.with_name("successful-backups")
            backups.rename(archived)
            backups.write_bytes(b"blocked destination")
            send("7")
            backup_label("BACKUP FAILED")
            if backups.read_bytes() != b"blocked destination" or save.read_bytes() != aimed:
                raise RuntimeError("Failed export touched the blocked destination or autosave")
            if any((archived / path.name).read_bytes() != edited for path in copies):
                raise RuntimeError("Failed export changed the successful copies")
            # Keep the same paused session and retry once the destination is usable.
            blocker = backups.with_name("blocked-backups")
            backups.rename(blocker)
            send("7")
            backup_label("BACKUP SAVED")
            retry, = wait_for(lambda: list(backups.glob("*.ocr")) or None, "retried backup")
            if retry.read_bytes() != edited or save.read_bytes() != aimed:
                raise RuntimeError("Retry lost the unsaved edit or touched the autosave")
            if blocker.read_bytes() != b"blocked destination":
                raise RuntimeError("Retry changed the original blocking file")
            retried = backups.with_name("retried-backups")
            backups.rename(retried)
            blocker.rename(backups)
            send("re")
            backup_label("F7 BACKUP")
            close_game(app)
            if save.read_bytes() != edited:
                raise RuntimeError("Backup differs from the exact island saved at normal close")
            def blocked_close():
                active, window = fullscreen_game()
                previous_save = save.with_name("saved-before-close")
                save.rename(previous_save)
                save.mkdir()
                if not all(r["success"] for r in sway(f"[con_id={window}] kill")):
                    raise RuntimeError("Could not request close in the private compositor")
                expect_label(active, window, "SAVE FAILED", 574, 24, 11)
                expect_label(active, window, "F8 DISCARD", 574, 38, 11)
                if previous_save.read_bytes() != edited or not save.is_dir() or list(save.iterdir()):
                    raise RuntimeError("Failed close altered the save or blocked destination")
                return active, previous_save

            app, previous = blocked_close()
            save.rmdir()
            previous.rename(save)
            inode = save.stat().st_ino
            close_game(app)  # A second ordinary close retries, rather than discarding.
            if save.stat().st_ino == inode or save.read_bytes() != edited:
                raise RuntimeError("Close retry did not save the exact island")

            app, previous = blocked_close()
            send("8")
            if app.wait(timeout=5):
                raise RuntimeError("Explicit discard did not exit successfully")
            closed_game_pids.append(app.pid)
            if previous.read_bytes() != edited or not save.is_dir() or list(save.iterdir()):
                raise RuntimeError("Explicit discard touched the previous save or blocked destination")
            save.rmdir()
            previous.rename(save)

            app, node = fullscreen_game("--preview-backup", str(archived / first.name))
            expect_label(app, node, "NORMAL", 658, 390, 6)
            absent = {label_mask(label, 13) for label in ("F7 BACKUP", "BACKUP SAVED", "BACKUP FAILED")}
            if read_label(app, node, 562, 412, 13) in absent:
                raise RuntimeError("Read-only preview rendered a backup action")
            send("7")
            close_game(app)
            if backups.read_bytes() != b"blocked destination" or save.read_bytes() != edited:
                raise RuntimeError("Read-only preview touched the normal save or backup destination")
            finish_keyboard()
            print("Desktop failed close kept the island open; retry saved it and explicit discard preserved the prior save.")
            print("Desktop F5 failure rendered a warning; retry cleared it and saved exact bytes.")
            print("Desktop live backup: ready, saved, and failed labels rendered; preview has no backup action.")
            print("Original backups and the same-session retry matched the unsaved edit; autosave was unchanged until normal close.")
            return

        if mode == "save-lifecycle":
            baseline_data = work / "baseline-data"
            baseline_data.mkdir()
            baseline, _ = open_game(env={**game_env, "XDG_DATA_HOME": str(baseline_data)})
            baseline_save = baseline_data / "Ochre Reach/island.save"
            if baseline_save.exists():
                raise RuntimeError("Baseline slot was written before window close")
            close_game(baseline)
            if not baseline_save.exists():
                raise RuntimeError("Normal window close did not create the baseline save")
            default = baseline_save.read_bytes()
            if len(default) != 55324 or default[:4] != b"OCR1":
                raise RuntimeError("Unexpected baseline world format")

            app, _ = open_game(env=game_env)
            send("rw")
            time.sleep(0.6)
            send("W")
            if save.exists():
                raise RuntimeError("New save was written before window close")
            close_game(app)
            coords = read_position("save written on normal window close without F5")
            if coords == struct.unpack_from("<iii", default, 4)[::2]:
                raise RuntimeError("Window close did not persist the new player position")
            closed_snapshot = save.read_bytes()

            app, _ = open_game(env=game_env)
            send("s")
            read_position("fresh F5 save from the reopened game")
            if save.read_bytes() != closed_snapshot:
                raise RuntimeError("Reopened desktop did not load the exact saved world")
            close_game(app)
            # Use a normal save with a known downward view so the edit has a
            # nearby target without depending on pointer acceleration.
            edit_data = work / "edit-data"
            edit_save = edit_data / "Ochre Reach/island.save"
            edit_save.parent.mkdir(parents=True)
            aimed = bytearray(default)
            struct.pack_into("<i", aimed, 24, -750)
            edit_save.write_bytes(aimed)
            edit_env = {**game_env, "XDG_DATA_HOME": str(edit_data)}
            app, _ = open_game(env=edit_env)
            send("mr")
            # Give the compositor and game time to negotiate pointer capture
            # before the next click goes through the ordinary break handler.
            time.sleep(0.15)
            send("c")
            time.sleep(0.15)
            close_game(app)
            edited = edit_save.read_bytes()
            delta = [(a, b) for a, b in zip(aimed[28:], edited[28:], strict=True) if a != b]
            if len(delta) != 1 or delta[0][0] not in range(1, 6) or delta[0][1] != 0:
                raise RuntimeError(f"Expected one solid voxel to be removed; {len(delta)} voxel(s) changed")

            app, _ = open_game(env=edit_env)
            save = edit_save
            stat = save.stat()
            position = (stat.st_ino, stat.st_mtime_ns)
            send("s")
            read_position("fresh F5 save after reopening the edited world")
            if save.read_bytes() != edited:
                raise RuntimeError("Reopened desktop did not load the exact edited world")
            close_game(app)
            print("desktop save lifecycle: player position and one broken block survived normal close/reopen")

            app, _ = open_game(env={**game_env, "XDG_DATA_HOME": str(baseline_data)})
            save = baseline_save
            ground = struct.unpack_from("<iii", default, 4)
            stat = save.stat()
            position = (stat.st_ino, stat.st_mtime_ns)

            def saved_jump_pose():
                send("s")
                read_position("fresh F5 jump snapshot")
                return struct.unpack_from("<iii", save.read_bytes(), 4)

            def jump_and_land():
                def above_ground():
                    pose = saved_jump_pose()
                    return pose if pose[1] > ground[1] else None

                send("h")
                x, _, z = wait_for(above_ground, "lift from a fresh Space press")
                if (x, z) != (ground[0], ground[2]):
                    raise RuntimeError("Stationary desktop jump moved horizontally")
                wait_for(lambda: saved_jump_pose() == ground or None, "landing at the starting pose")

            send("r")
            jump_and_land()
            until = time.monotonic() + 0.65
            while time.monotonic() < until:
                if saved_jump_pose() != ground:
                    raise RuntimeError("Holding Space triggered another desktop jump")
            send("H")
            jump_and_land()
            send("H")
            close_game(app)
            finish_keyboard()
            print("Desktop Space jump passed: lift, exact landing, no held-key repeat, and a fresh jump.")
            return

        if mode in ("pause-buffers", "hardware-gl-frame-pacing"):
            game_env["WAYLAND_DEBUG"] = "client"
        app_args = [timing_flags[mode]] if mode in timing_flags else []
        app, app_id = open_game(*app_args, env=game_env)

        if mode == "hardware-gl-frame-pacing":
            frame_pacing(app, send, work / "game.log", read_position, os.environ["OCHRE_DRM_RENDER_NODE"])
            close_game(app)
            finish_keyboard()
            return

        if mode in ("pause-report", "pause-buffers", "pause-gpu", "hardware-gl-walk-report"):
            gpu_node = os.environ["OCHRE_DRM_RENDER_NODE"] if mode in ("pause-gpu", "hardware-gl-walk-report") else None
            pause_probe(app, send, work / "game.log", read_position,
                        trace=mode == "pause-buffers", gpu_node=gpu_node,
                        sustained=mode == "hardware-gl-walk-report")
            finish_keyboard()
            return
        if mode in timing_flags:
            measure(send, work / "game.log", hardware_gl=mode == "hardware-timing")
            finish_keyboard()
            return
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
        close_game(app)
        print("desktop focus input: movement, focus pause, held-key clearing, fresh movement passed")

        keyboard_data = work / "keyboard-data"
        keyboard_data.mkdir()
        save = keyboard_data / "Ochre Reach/island.save"
        position = None
        app, keyboard_app_id = open_game(env={**game_env, "XDG_DATA_HOME": str(keyboard_data)})
        check_hud = os.environ.get("OCHRE_TEST_TARGET_HUD") == "1"

        if check_hud:
            if not all(r["success"] for r in sway(f"[con_id={keyboard_app_id}] fullscreen enable")):
                raise RuntimeError("Could not fullscreen the test game on the private output")
            wait_for(lambda: next((True for n in views(sway("-t", "get_tree"))
                                   if n["id"] == keyboard_app_id and n.get("focused")
                                   and n["rect"] == {"x": 0, "y": 0, "width": 1280, "height": 720}), None),
                     "exact fullscreen test window")

        def ring_visible():
            # Read only a tiny crop of the private headless output into memory.
            ppm = subprocess.check_output(["grim", "-s", "1", "-g", "624,344 32x32",
                                           "-t", "ppm", "-"], timeout=3)
            header = re.match(rb"P6\s+32\s+32\s+255\n", ppm)
            if not header or len(ppm) - header.end() != 32 * 32 * 3:
                raise RuntimeError("Unexpected private reticle crop format")
            gold, outer_dark = [0] * 4, [0] * 4
            for y in range(32):
                for x in range(32):
                    radius_squared = (x - 15.5)**2 + (y - 15.5)**2
                    i = header.end() + (y * 32 + x) * 3
                    red, green, blue = ppm[i:i+3]
                    quadrant = 2*(y >= 16) + (x >= 16)
                    if 84 <= radius_squared <= 116:
                        if red >= 248 and 185 <= green <= 232 and 72 <= blue <= 162:
                            gold[quadrant] += 1
                    if 124 <= radius_squared <= 142 and max(red, green, blue) < 65:
                        outer_dark[quadrant] += 1
            return all(g >= 12 and d >= 8 for g, d in zip(gold, outer_dark, strict=True))


        def keyboard_snapshot(label):
            send("s")
            read_position(label)
            return save.read_bytes()

        start = keyboard_snapshot("before keyboard aiming")
        send("rj")
        time.sleep(0.12)
        send("Jk")
        time.sleep(0.61)
        send("K")
        aimed = keyboard_snapshot("after keyboard aiming")
        start_yaw, start_pitch = struct.unpack_from("<ii", start, 20)
        yaw, pitch = struct.unpack_from("<ii", aimed, 20)
        if yaw == start_yaw or not (-850 < pitch < start_pitch - 250):
            raise RuntimeError(f"IJKL did not aim at terrain: yaw={yaw}, pitch={pitch}")
        time.sleep(0.2)
        if keyboard_snapshot("after aim release")[20:28] != aimed[20:28]:
            raise RuntimeError("Aim continued after key release")
        if check_hud:
            wait_for(lambda: ring_visible() or None, "bright target ring in all four quadrants")
            send("e")
            wait_for(lambda: not ring_visible() or None, "pause panel without the target ring")
            send("r")
            wait_for(lambda: ring_visible() or None, "target ring after explicit resume")
            after_hud = keyboard_snapshot("after reticle render and pause")
            if after_hud[20:] != aimed[20:]:
                raise RuntimeError("Rendering the aiming cue changed angle or voxel data")
        send("f")
        broken = keyboard_snapshot("after F break")
        index = removed_voxel(aimed[28:], broken[28:])
        empty = broken[28:]
        # Start away from the default and end with a persistent change from
        # the original block, even if the aim landed on an adjacent material.
        materials = [("2", 2, "Clay"), ("3", 3, "Chalk"), ("1", 1, "Ochre"),
                     ("4", 4, "Timber"), ("5", 5, "Teal")]
        if aimed[28 + index] == 5:
            materials[-2], materials[-1] = materials[-1], materials[-2]
        last_key = materials[-1][0]
        for key, material, name in materials:
            send(key + "g")
            placed = keyboard_snapshot(f"after placing {name}")
            expected = bytearray(empty)
            expected[index] = material
            if placed[28:] != expected:
                raise RuntimeError(f"Key {key} and G did not place only {name} in voxel {index}")
            if key != last_key:
                send("f")
                cleared = keyboard_snapshot(f"after breaking {name}")
                if cleared[28:] != empty:
                    raise RuntimeError(f"F did not clear only the placed {name} from voxel {index}")
        if check_hud:
            send("i")
            time.sleep(1.6)
            send("I")
            sky = keyboard_snapshot("aimed up at the sky")
            if struct.unpack_from("<i", sky, 24)[0] < 350 or ring_visible():
                raise RuntimeError("Verified sky aim did not clear the ring")
            print("desktop target HUD: bright ring on breakable block, absent on pause and sky, exact edit passed")
        send("e")
        final = keyboard_snapshot("after pausing with the final material")
        if final[28:] != placed[28:]:
            raise RuntimeError("Pausing changed the final placed material")
        close_game(app)
        if save.read_bytes() != final:
            raise RuntimeError("Normal close changed the paused edited save")
        app, _ = open_game(env={**game_env, "XDG_DATA_HOME": str(keyboard_data)})
        if keyboard_snapshot("after reopening the final palette edit") != final:
            raise RuntimeError("Reopening did not preserve the exact edited save")
        close_game(app)
        finish_keyboard()
        print("desktop keyboard building: all five keys placed their exact material; the final edit survived reopening")
        if os.environ.get("OCHRE_DESKTOP_COVERAGE") == "1":
            print("desktop coverage closed game PIDs:", *closed_game_pids)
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
    main(sys.argv[1], sys.argv[2], sys.argv[3], Path(sys.argv[4]))
