# Benchmarks

Use the fixed seed 87, 600-tick fixture and uninstrumented release builds:

```sh
cargo run --locked --release -p island-core --example replay
cargo run --locked --release -p island-core --example replay -- --bytes | sha256sum
node scripts/verify-replay.mjs
```

Result fields separate generation, simulation, mesh creation, triangle count and save bytes. Run one warm-up and at least ten fresh processes per comparable host; keep idle conditions, toolchain, power mode and display settings constant. Report median and p95 per distinct workload, not FPS inferred from CPU callbacks. One Omarchy ARM64 smoke sample measured about 0.032 ms generation, 0.042 ms for 600 no-render ticks and 0.514 ms mesh creation. These are not frame or startup results. The fixture produced 16,360 triangles and a 55,324-byte save. The current uncompressed optimized WASM module is 28,126 bytes; code size excludes HTML, JS and other site files. The Linux ARM64 desktop release was 8,396,672 bytes, with one startup frame verified on isolated software GLES (not a hardware benchmark). Engine runtime dependencies: zero. Confirm binary sizes and dependency counts with the exact platform build and feature set.

Remaining benchmark work: record real cold-start times, process CPU, peak RSS, GPU busy time, p50/p95/p99 frame time and input-to-presentation separately on target machines. Baseline each GPU backend and window/display profile before setting noisy timing thresholds. Do not compare the software WebGL CI smoke against hardware. The first automatic checks are functional replay parity, a 40 KiB uncompressed WASM size ceiling, and core line coverage; hardware performance regressions are not yet enforced.

## Release footprint by component

From a clean checkout with the pinned Rust and Node toolchains, the WASM
target, locked Cargo dependencies cached, and the locked web dependencies
installed with `npm --prefix web ci`, run:

```sh
RUSTUP_TOOLCHAIN=1.100.1 python3 -B scripts/report-release-footprint.py
python3 -B scripts/test-release-footprint.py
```

Pass `--include-gamepad` only when the native build prerequisites for that
feature are available. Use the same `PAGES_BASE` when comparing static
bundles. The report builds stripped release outputs, then immediately
measures the files produced for each configuration. It counts distinct
external package names and versions in Cargo's target-specific normal
dependency graph, excluding workspace crates and build/dev edges. That is
a graph count, not the number of independently shipped libraries. The
optional server and gamepad configurations are separate.

For the web client, raw WASM is already included in total static bytes.
The npm count is lockfile entries for build tooling, including represented
optional platforms and nested copies; those npm packages do not ship to the
player. Static bytes are uncompressed files, not transferred bytes, and do
not measure the offline cache or browser memory.

On Dec 20 on Omarchy, source `708bb86` with Rust 1.100.1, Node 26.15.1,
npm 11.21.3, Astro 7.5.2, and the Pages subpath:

| Configuration | Uncompressed artifact bytes | External Cargo package versions |
| --- | ---: | ---: |
| Linux ARM64 desktop, default | 8,396,672 | 118 |
| Linux ARM64 desktop, gamepad | 8,920,968 | 127 |
| Linux ARM64 optional server | 4,485,280 | 74 |
| Browser WASM bridge | 28,429 | 0 |
| Complete static site (includes WASM) | 47,833 | Not a Cargo artifact |

The shared Rust simulation also has zero external normal dependencies. The
web build lockfile has 283 package entries excluding its root. The table
does not infer sizes or dependency counts for Windows, macOS, iOS or Android.

## Cold browser startup transfer

Build the static release with its Pages base, then run the report in both
transport modes (the build command installs only the project's npm dependencies):

```sh
export PAGES_BASE=/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/
./scripts/build-web.sh
node web/tests/report-startup-transfer.mjs gzip
node web/tests/report-startup-transfer.mjs identity
```

Each invocation launches a fresh, disposable Chromium profile and serves the
built files over loopback with a one-hour HTTP-cache lifetime. The server
counts successful response-body bytes, including service-worker requests,
at the first observation of the enabled Play button and again when the
offline cache reports ready. The Play snapshot can include concurrent
offline setup (the script records completed transfers at observation time,
not a critical path or latency). Gzip uses level 6; identity is uncompressed.
The count excludes headers, protocol overhead, and browser background traffic.
This is a reproducible local baseline, not the GitHub Pages CDN response.

On Dec 20, two fresh runs per encoding on Omarchy ARM64 (source `d7e344d`,
Chromium 159.0.8154.112, Node 26.15.1) agreed: **19,629 gzip bytes** or
**47,833 identity bytes**, in four successful responses at both checkpoints.
The WASM accounted for 11,438 gzip bytes. Offline setup completed without
additional response bodies under this fixture's cache policy.

## Repeatable CPU replay report

From a clean checkout on a quiet machine, build without coverage or profiling
flags, then report 20 fresh processes (plus one discarded warm-up):

```sh
cargo build --locked --release -p island-core --example replay
node scripts/bench-release.mjs target/release/examples/replay 20 > /tmp/ochre-replay.json
node --test scripts/bench-release.test.mjs
```

On Windows use the `.exe` suffix and redirect to a path outside the checkout.
Launch timing includes process startup, the full replay, and exit. It is not
time to first frame or a cold filesystem test. The reported byte size is that
of the replay tool, not the game distribution.

## Linux headless desktop launch report

With Sway, Mesa software GL and Python 3 already installed, build a locked,
uninstrumented release and record twenty fresh processes:

```sh
cargo build --locked --release -p ochre-desktop
./scripts/smoke-desktop-linux.sh --report 20 target/release/ochre-desktop > /tmp/ochre-desktop-launch.json
```

The compositor starts before measurement and stays up for all launches.
One unmeasured warm-up shares the temporary Mesa cache with later launches.
Each sample is **launch through one presentation and clean exit**, not an
exact time-to-first-frame measurement. The report includes raw and median/p95
wall, user CPU and system CPU times, the maximum Linux child peak RSS across
measured launches (not compositor memory), and binary size and SHA-256.
Record the source revision and Mesa/Sway versions alongside comparisons.
This is a software startup baseline, not cold boot, an interactive frame-time
benchmark, or a measure of GPU usage.

### Desktop save-recovery comparison (2026-12-21)

Compared `29cc526` (before failed-close recovery) with `a3d52c2`
(merged [PR #262](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/262)).
Both default Linux ARM64 release binaries were built uninstrumented with
Rust 1.100.1. Ran the same software GL launch report on Omarchy
(Sway 1.12, Mesa Aurora 26.3.0 development build `2ca4e495d9e`).
Used ABBA then BAAB order, 20 measured fresh processes and one warm-up per
batch, with a separate private compositor and temporary cache per batch.

| Metric | Before | After |
| --- | ---: | ---: |
| Batch median launch, present, exit | 48.74–49.77 ms | 49.62–50.39 ms |
| Batch p95 launch, present, exit | 50.80–51.25 ms | 50.81–76.48 ms |
| Largest measured game-process RSS | 125,472 KiB | 125,216 KiB |
| Executable bytes | 8,396,672 | 8,462,208 |
| Gzip bytes (`gzip -nc`) | 3,419,435 | 3,420,935 |

The timings and peak memory were close in this workload. One after batch
had a 76.48 ms p95; the other three were 50.81–51.80 ms, so this does not
establish a repeatable tail regression or prove there is none. Executable
file size stepped up by 64 KiB at an ELF segment alignment boundary; gzip
grew by 1,500 bytes. No dependency changes. This is not a cold-boot,
hardware GPU, or save-failure-path benchmark.

### Linux hardware GL launch report

On a quiet Linux machine with hardware GLES support already installed,
supply its DRM render node (the one below is Omarchy's):

```sh
cargo build --locked --release -p ochre-desktop
./scripts/smoke-desktop-linux.sh --hardware-gl-report /dev/dri/renderD128 20 target/release/ochre-desktop
```

This uses a private headless Sway session with a GLES compositor instead
of Pixman. Every launch must identify the same GL adapter, reported by
wgpu as an integrated or discrete GPU, and submit one frame. CPU or
unidentified adapters fail rather than silently becoming a software result.

On Omarchy ARM64 (Linux 7.3, Sway 1.12, Mesa Aurora 26.3-devel),
the Apple M1 Pro GLES run measured 23.9 ms median,
25.5 ms p95, and 83.1 MiB maximum game-process RSS. The same 8,396,672-byte
binary under private Pixman/software GLES measured 48.2 ms median, 50.1 ms
p95, and 121.2 MiB maximum RSS. Each run used 20 processes and one
discarded warm-up. The compositor and driver both differ, so these are
launch-through-exit baselines, not isolated GPU speedups, GPU utilization,
first visible frame, or physical display measurements. The private Pixman
session did not expose a usable wgpu Vulkan surface on this setup;
no driver or system configuration was changed.

## Linux desktop input-to-submit diagnostic

This is a separate opt-in diagnostic build, **not** the uninstrumented
release benchmark above. With the private Sway/Wayland test tools
(Python 3, C compiler, pkg-config, Mesa software GL, and Wayland
client/xkbcommon development files):

```sh
CARGO_TARGET_DIR=target/input-timing cargo build --locked --release -p ochre-desktop --features input-timing
./scripts/smoke-desktop-linux.sh --input-timing target/input-timing/release/ochre-desktop
```

In each new game process, the private virtual keyboard alternates W/S
at fixed-seed intervals, with one press in flight. Timing starts when
the app accepts the fresh press and ends after wgpu submits and
schedules the first redraw reflecting horizontal movement. Saves,
first-frame startup, keyboard delivery time, and harness polling
are not timed. The JSON reports the surface size, five discarded
warm-up presses, 24 measured intervals, misses, and p50/nearest-rank
p95. An unmatched press stops the run rather than matching it to a
later frame; an incomplete run does not report percentiles.

On Omarchy ARM64 with a 1000×680 software GL surface, three runs
had p50 12.4–15.2 ms and p95 21.0–24.0 ms, with no misses. This is
application input to redraw submission, not GPU completion, physical
display latency, or a performance gate. No screen or user inputs are
sampled.

With access to a DRM render node, repeat the same input sequence on
hardware OpenGL using the exact same diagnostic executable:

```sh
./scripts/smoke-desktop-linux.sh --hardware-gl-input-timing /dev/dri/renderD128 target/input-timing/release/ochre-desktop
```

The private compositor uses GLES instead of Pixman for this mode.
The application must verify an integrated or discrete OpenGL adapter
before a timing report is accepted. The JSON names that adapter.
On Omarchy ARM64 (Apple M1 Pro, 1000×680), three interleaved fresh runs
per mode yielded these ranges of per-run percentiles, with no missed
presses (72 measured per mode):

| Private compositor / application renderer | p50 | p95 |
| --- | ---: | ---: |
| Pixman / software GL | 14.0–14.7 ms | 21.8–23.6 ms |
| GLES / Apple M1 Pro GL | 5.5–7.1 ms | 16.3–17.1 ms |

Both the compositor and application backend configuration differ, so
this is a comparison of two setups, not an isolated GPU speedup or
a measurement of what reaches a physical display.

## Linux desktop CPU and buffer activity while paused

Build the normal desktop release with default features. These commands use
a disposable Sway session, software GL, a 1280×720 virtual output, and test
input and saves only:

```sh
cargo build --locked --release -p ochre-desktop
./scripts/smoke-desktop-linux.sh --pause-report target/release/ochre-desktop
./scripts/smoke-desktop-linux.sh --pause-buffers target/release/ochre-desktop
```

Both tests move for one second, press Esc, settle, and sample a five-second
pause. Private F5 saves verify movement before and after that interval and
no position change during it. The CPU report uses Linux process user and
system ticks without tracing. Only the separate buffer test enables Wayland
client logging and counts non-null buffer attachments, not displayed
frames or simulation ticks. It requires attachments while moving and none
during the quiet pause.

On Omarchy ARM64, three default release runs registered zero process CPU
ticks across each five-second pause (10 ms accounting resolution). A
separate trace observed 60 buffer attachments while moving and zero while
paused. These results exclude the compositor and are not GPU utilization
or a wall-power estimate. There is no numeric CPU gate. The optional
gamepad build was not measured: while focused and visible its backend can
poll every 32 ms to support Start/Menu resume without redrawing.

### Optional desktop controller size

Omarchy ARM64, Rust 1.100.1, release profile (thin LTO and stripped symbols).
The uninstrumented desktop executable was 8,396,672 bytes both before this
change and with the `gamepad` feature off. With `gamepad` enabled it was
8,855,432 bytes (+458,760 bytes, about 5.5%) and linked nine additional
target-specific Cargo packages, including GilRs and its evdev adapter.
Physical controller latency, frame pacing and compatibility were not measured.

Repeat with either no features or `--features gamepad`:

```sh
cargo build --locked --release -p ochre-desktop --features gamepad
wc -c target/release/ochre-desktop
cargo tree --locked -p ochre-desktop --features gamepad --edges normal --prefix none \
  | sed 's/ (\*)$//' | sort -u
```

### Browser block-edit cues

On Omarchy ARM64 with Node 26.15.1 and Astro 7.5.2, the production entry
script grew from 6,899 to 7,916 bytes (+1,017). Gzip `-n -9` grew from
3,206 to 3,719 bytes (+513). These are static bundle sizes, not transfer
timings. There are no new packages, audio assets, or WASM changes; two short
buffers are synthesized on demand and reused. The 600-tick native/WASM
world replay is unchanged.

## CPU edit and mesh rebuild

Run ten fresh, uninstrumented release processes on a quiet host:

```sh
cargo build --locked --release -p island-core --example edit_mesh
for i in $(seq 10); do ./target/release/examples/edit_mesh; done
```

Use your target directory if it differs (and the `.exe` suffix on Windows).
Each process uses seed 87 and a fixed spawn aim. It warms both terrain
variants, then times 100 break/replace pairs. Each sample includes the
raycast edit and a full CPU mesh rebuild into a reused buffer. The fixture
checks for 16,360 triangles after breaking, 16,352 after restoring, and no
buffer growth during the measured loop. JSON reports nearest-rank
p50/p95/p99 separately for each edit; timings exclude warm-up, startup,
draws, GPU uploads and presentation.

On Omarchy ARM64 with Rust 1.100.1 (Dec 19, 2026), ten launches had per-launch
p50s of 0.383–0.390 ms for break and 0.383–0.387 ms for place (rounded);
p95 stayed below 0.420 ms in both cases. This is a local CPU baseline,
not a frame-time result or a CI threshold.

## Browser draw pacing (software reference)

Build the production bundle and serve it locally:

```sh
./scripts/build-web.sh
npm --prefix web run preview -- --host 127.0.0.1 --port 4321
```

In another shell, run the opt-in benchmark from the repository root:

```sh
TEST_URL=http://127.0.0.1:4321/ CHROMIUM=chromium \
  node web/tests/browser-smoke.mjs --draw-pacing
```

If built with `PAGES_BASE`, add that path to `TEST_URL`. Each launch uses
a new Chromium profile, a 390×740 canvas at DPR 1, and software SwiftShader.
It enters the fresh island using a touch event, then alternates small
horizontal touch movements through the game's normal look handler.
The test observes 150 WebGL draw submissions; it discards the first 29
intervals and emits the remaining 120 with nearest-rank p50/p95/p99.
The bundle is unchanged; the test adds a thin draw wrapper in the
test browser only and does not read pixels during measurement.

These are intervals between WebGL draws during a moving camera workload.
They include browser scheduling but do not measure GPU completion,
presentation, input latency, idle rendering, or physical display FPS.
Compare repeated runs on the same browser/backend and canvas size; no
timing threshold is enforced.

Three Omarchy ARM64 launches with Chromium 159.0.8154.112 (Dec 19, 2026)
reported p50 16.7 ms, p95 16.9–33.4 ms, and p99 16.9–33.5 ms across
launches. The tail varied even at the same settings.

### Offline world backup download

The production entry script increased from 7,916 to 8,350 bytes (+434),
or from 3,719 to 3,893 with gzip `-n -9` (+174), on Omarchy using the
same pinned Node/Astro toolchain. The Rust/WASM bundle and save format did
not change. Backups are copied into a browser Blob only when requested;
no file upload or persistent background work is used.

### Offline backup restore

The guard and restore panel increased the production entry script by 901
bytes (+290 gzip `-n -9`) and the optimized browser WASM by 303 bytes
(28,126 → 28,429). No save format or game-rule change. Validation runs
only when selecting and confirming a file, never in the frame loop.

### Browser rendering while paused

Run `npm --prefix web run test:smoke -- --desktop-controls` against the local production preview. The Chromium probe counts page animation-frame requests, delivered callbacks, and game WebGL draws. It first requires movement to produce at least three draws, releases pointer lock, waits 200 ms for the transition, then samples the visible, focused, paused page for 1,000 ms. The stable-paused target is zero for all three counters. The check then resumes with fresh input. These counts do not measure browser-wide CPU/GPU use, compositor work, physical display FPS, or the cost of a hidden tab.

### Linux GPU engine time: movement versus pause

On a Linux machine with an accessible render node and driver-provided [DRM client engine counters](https://docs.kernel.org/gpu/drm-usage-stats.html), run the uninstrumented default release executable in a private Wayland session:

```sh
scripts/smoke-desktop-linux.sh --pause-gpu /dev/dri/renderD128 target/release/ochre-desktop
```

The probe reads `/proc/<game-pid>/fdinfo` only for the selected render node, deduplicates descriptors by DRM client, and compares each engine separately. It samples one second of W movement and five seconds of settled Escape pause; no physical display is used. Missing, changing, or regressing counters do not produce a utilization estimate. It also checks that the player moves, stays put while paused, and moves again on fresh input.

On Omarchy ARM64 (Apple M1 Pro, Aurora), three runs recorded 5.1–13.0 ms vertex, 15.4–18.5 ms fragment, and 2.9–4.7 ms compute engine time during each one-second movement sample. All three reported zero additional nanoseconds per engine during the steady five-second pause. These are game-client counters only, not whole-GPU utilization, compositor time, or display timing. Engine work can overlap; do not sum the counters into a utilization percentage.

The same untraced probe also reports game-process user + system CPU ticks,
resident memory at the end of each sample (`VmRSS`), and the peak since
launch (`VmHWM`), excluding the compositor and other processes. `VmHWM` is
not a per-phase peak; neither field measures GPU memory. Run
`python3 -B scripts/test-desktop-pause-report.py` for parser and counter tests.

On Dec 20, three fresh Omarchy ARM64 runs with the default release built
from `801e2bc` (Rust 1.100.1, Apple M1 Pro hardware GL/Aurora) measured
1, 2, and 1 CPU ticks during the one-second movement samples (10 ms per
tick). Each five-second pause added zero CPU ticks and zero nanoseconds
in the sampled GPU engines. Game-process RSS was 100.9–101.4 MiB at
both sample endpoints, with no change within a run. These short samples
do not establish a utilization or memory threshold.

### Sustained Linux movement resource report

Use the same uninstrumented release in an isolated hardware GL session:

```sh
scripts/smoke-desktop-linux.sh --hardware-gl-walk-report /dev/dri/renderD128 target/release/ochre-desktop
```

After a 350 ms settle, the virtual keyboard alternates 21 half-second
W/S holds (10.5 seconds nominal) on the same fresh island. Reversing limits
travel; the final hold is forward so a fresh saved position can verify
movement. The probe then samples a five-second pause and verifies fresh
movement on resume. Save checks are outside the timed windows. CPU is
reported as a percentage of one core, alongside per-engine GPU time and
resident memory. The workload has no block edits and does not represent
display FPS or GPU occupancy.

On Dec 20, three fresh Omarchy ARM64 runs with Rust 1.100.1 and Apple
M1 Pro hardware GL/Aurora (release source `436bcac`) recorded 14–18 CPU
ticks over 10.50 seconds (1.33–1.71% of one core). End-of-sample RSS
was 101.4–101.9 MiB, unchanged after each pause. The pause samples
added no CPU ticks or GPU engine time at the counters' resolution.
These are per-process baselines, not acceptance thresholds.

### Linux block-edit resource report

Run against the same default release as the walking baseline:

```sh
scripts/smoke-desktop-linux.sh --hardware-gl-edit-report /dev/dri/renderD128 target/release/ochre-desktop
```

A disposable save starts with a fixed aim at terrain. The private
Wayland pointer warms one break/place pair and verifies that placement
replaces the same voxel. The timed stationary workload sends 21 break
and 20 place inputs at 250 ms intervals and must finish with the expected
voxel removed. The report samples CPU ticks, process RSS and per-engine
GPU time. Saves and warm-up are excluded. The counts are inputs sent and
the checks verify the warm-up and final voxel states, not individual edit
latency or every intermediate presentation.

On Dec 20, three fresh Omarchy ARM64 runs (Apple M1 Pro hardware GL/Aurora,
Rust 1.100.1, release source `28c514e`) took about 10.25 seconds and used
0.39–0.68% of one CPU core, with 98.8–99.3 MiB game-process RSS. Recorded
GPU engine time was 2.98–3.29 ms vertex, 2.53–2.64 ms fragment, and
3.55–3.67 ms compute per run. This workload stands still between edits,
so it should not be used to infer the incremental cost of editing while
walking, or compared as a per-frame cost.

### Linux hardware GL buffer-commit pacing

Run the default release binary in a disposable Sway session with an
accessible DRM render node and per-client engine counters:

```sh
cargo build --locked --release -p ochre-desktop
scripts/smoke-desktop-linux.sh --hardware-gl-frame-pacing /dev/dri/renderD128 target/release/ochre-desktop
python3 -B scripts/test-desktop-frame-pacing.py
```

Each fresh process starts a new world, holds W, settles for 350 ms, and
samples for 2.5 seconds on the private 1280×720 headless output. The probe
requires a changed saved player position and nonzero individual game GPU
engine activity on the nominated render node. It uses the client Wayland
trace to match game-buffer attachments followed by commits on the exact titled
surface, skipping setup, decorations, null attachments, and empty commits.
The report gives the median, nearest-rank p95 and p99, and maximum interval.
Missing or ambiguous surface evidence cannot produce a successful report.

Three serialized Omarchy ARM64 runs on Apple M1 Pro hardware GL measured
149–150 intervals each: p50 16.66–16.67 ms, p95 16.84–17.26 ms, p99
17.35–19.18 ms, and maximum 17.52–19.26 ms. The uninstrumented binary was
built with Rust 1.100.1 at source `c1ae02c`. Wayland client logging is enabled
for this diagnostic and can affect timing. These are intervals between
buffer submission requests, **not** presentation feedback, physical
display FPS, GPU completion latency, or a CI timing gate.

### Shared break-target query (CPU only)

```sh
cargo build --locked --release -p island-core --example aim_query
for run in {1..10}; do target/release/examples/aim_query; done
cargo test --locked -p island-core --example aim_query
```

The exact targeting code used by the crosshair runs against three fixed worlds:
a block half a unit away, a block 5.5 units away, and a full-reach miss in
empty space. Each process warms three batches, then samples 31 batches of
16,384 calls per case in rotating order. It checks every batch's hit count
and verifies that the queries leave snapshot bytes and world revision unchanged.
The timings include the small loop and result-counting overhead.

On Dec 20, ten fresh Omarchy ARM64 release runs (Apple M1 Pro, Rust 1.100.1,
game source `82d897e`) produced these per-process ranges:

| Case | Median batch mean (ns/query) | p95 batch mean (ns/query) |
| --- | ---: | ---: |
| Near | 32–35 | 33–36 |
| Far | 326–343 | 327–349 |
| Miss | 346–359 | 347–370 |

These are percentiles of **batch averages**, not individual query latency.
The repeated fixtures warm the CPU caches and do not cover arbitrary terrain
or estimate the cost of updating the HUD, crossing WASM/JNI, rendering, or
presenting frames. No timing threshold is enforced.

### Optional save server: warm loopback RPC latency

Run the following from a fresh checkout with a writable scratch filesystem.
It uses the normal, uninstrumented release server executable, a fresh test
database and an OS-assigned IPv4 loopback port. No external service is used.
On Linux, check the filesystem so a memory-backed result is not mislabeled:

```sh
scratch="$(mktemp -d "$PWD/save-bench.XXXXXX")"
findmnt -n -o FSTYPE,TARGET -T "$scratch"
for trial in 1 2 3 4 5; do
  TMPDIR="$scratch" cargo test --locked --release -p ochre-server --test rpc \
    local_save_rpc_latency -- --ignored --nocapture
done
rmdir "$scratch"
```

Each process warms up with 16 PUT/GET pairs, then measures 100 sequential
pairs through the same ConnectRPC client. The two fixed-seed, 55,324-byte
snapshots alternate in one slot, so every measured PUT is a replacement with
different contents. The timer includes the RPC client, encoding, loopback,
server queueing, validation and SQLite. Request construction and exact
GET byte comparisons are outside the timed window. The report gives separate
nearest-rank p50/p95 values for PUT and GET. The SQLite settings are not
changed; the journal mode is read from the database after the server exits.

These are sequential, warm, local end-to-end RPC times, not cold startup,
raw SQL, concurrent throughput, remote latency, or gameplay timing.

Baseline: December 20, 2026, Omarchy Linux ARM64 on Apple M1 Pro,
Rust 1.100.1, server source at `1fb62d8`, scratch DB on the Btrfs home
filesystem. All five fresh server processes reported `delete` journal mode
after shutdown and returned every world byte exactly. Ranges below are
across the five per-process reports, not pooled percentiles:

| Operation | p50 range | p95 range |
| --- | ---: | ---: |
| Replace world (PUT) | 26.91–27.74 ms | 29.75–30.90 ms |
| Read world (GET) | 0.137–0.144 ms | 0.181–0.378 ms |

### Shared world snapshot encoding and validation (CPU only)

```sh
cargo build --locked --release -p island-core --example snapshot
for run in {1..10}; do target/release/examples/snapshot; done
cargo test --locked -p island-core --example snapshot
```

The benchmark uses one deterministic island with a removed block and the
production `Game::save` and `Game::load` paths. It compares encoding, loading
the valid snapshot, rejecting a one-byte truncation, and rejecting an invalid
final voxel. Each fresh process warms three batches, then times 31 batches of
1,024 operations per case in rotating order. A valid round trip must match
every byte before timing, and every batch checks its result count or length.
Results include allocation and destruction when the operation creates a
snapshot or world, plus loop overhead.

On Dec 20, ten fresh release runs on Omarchy Linux ARM64 (Apple M1 Pro,
Rust 1.100.1, engine source `2a5ba7c`) gave these per-process ranges:

| Case | Median batch mean | p95 batch mean |
| --- | ---: | ---: |
| Encode 55,324 bytes | 0.95–1.00 µs | 1.02–1.10 µs |
| Validate and load | 18.89–18.96 µs | 18.99–19.18 µs |
| Reject a truncated snapshot | 0.65 ns | 0.69–0.77 ns |
| Reject an invalid final voxel | 17.85–17.93 µs | 17.94–18.06 µs |

These are percentiles of **warm batch averages**, not individual requests.
The sub-nanosecond truncation figure represents repeated short-circuit
checks in a tight loop, not the latency of rejecting a file. The workloads
do not include file I/O, OS pickers, browser or mobile bindings, terrain mesh
rebuild, or rendering. No timing threshold is enforced.

### Browser restore confirmation to first draw

Build the normal release WebAssembly and Astro site, then serve the compiled
site on loopback. From the workspace:

```sh
cargo build --locked --release --target wasm32-unknown-unknown -p island-browser
cp target/wasm32-unknown-unknown/release/island_browser.wasm web/public/game.wasm
npm --prefix web ci
npm --prefix web run build
npm --prefix web run preview -- --host 127.0.0.1 --port 4321
```

In another shell, run these serially with the preview still running:

```sh
for run in {1..5}; do
  TEST_URL=http://127.0.0.1:4321/ npm --prefix web run test:smoke -- --restore-draw
done
```

The loopback-only harness uses a fresh headless Chromium profile with
SwiftShader. Each run alternates two valid 55,324-byte snapshots of the
same terrain with visibly distinct viewpoints. It warms four restores,
then measures 24. The timer starts at the trusted **Replace world** click
and stops when the first game-canvas WebGL draw call returns. Each sample
must upload one mesh, use the incoming camera, and commit every expected
save byte. The report includes nearest-rank p50 and p95.

This includes validation, local storage, mesh rebuild and upload submission,
and waiting for the browser's animation callback. It excludes picker
interaction, file reading before confirmation, GPU completion, and physical
presentation. The test browser adds small timing hooks; the application
bundle and dependencies are unchanged. No timing threshold is enforced.

On Dec 20, five fresh Omarchy Linux ARM64 runs (Apple M1 Pro, Chromium
159.0.8154.112, SwiftShader, 390×740 canvas, app source `8fbaad3`) measured
16.5–16.7 ms p50 and 17.2–18.1 ms p95 per run. All 120 measured restores
submitted the expected camera and mesh and saved the exact requested bytes.
