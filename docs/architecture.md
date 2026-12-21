# ADR 0001: Build an offline island first

**Status:** accepted for the first playable slice.

One Cargo workspace and lockfile hold the engine and platform adapters. Keep the engine independent of GPU, networking, operating system, third-party crates and clock. The shell supplies integer movement, look and edit commands; the engine steps at 60 Hz. Q10 positions and integer collision and targeting give replayable behavior across native and WebAssembly. The mesh and camera use floating point only at the render boundary.

A dense bounded 48×24×48 voxel array offers simple indexing and predictable memory. Faces are culled against neighboring blocks and uploaded only when edited or restored. Full mesh rebuild on edit is deliberately simple; measure large edits before introducing chunk scheduling, greedy meshing, or an allocator. Floating-point pixels are **not** the parity contract.

The browser uses Astro as a build dependency, then serves static files and a small WebAssembly adapter. WebGL 2 is a thin display path that works without a WebGPU requirement. A service worker caches only same-origin static game files; worlds stay in local storage, not in the asset cache. Desktop uses winit and wgpu, no game engine or native widget framework. Both cooperate with their own event loops. Save format OCR1 is bounded and validated; a save is an engine snapshot, not a promise of arbitrary future compatibility.

**Current implementation:** desktop controller support is optional. The native Swift/Metal and Kotlin/OpenGL ES clients and optional Axum/ConnectRPC/SQLite server are in the workspace tree. Game rules remain in Rust. The [client verification matrix](client-verification.md) distinguishes builds, simulator/device runs, and offline save evidence. Keep credentials and network services out of the offline core. Live multiplayer, leaderboards and voice remain outside the first slice.

## Coverage and security

Core tests include replay/save round trips, movement/collision/edits, invalid saves, and mesh determinism. The core can be tested independently; no driver exclusions are applied to it. The initial automated line floor applies to the core only. Platform glue is checked by a browser smoke test and cross-platform native builds; the browser smoke samples actual rendered terrain and verifies a saved block edit, and opt-in visual, native interaction, mutation and adapter coverage reports document their own scope. These reports do not expand the required coverage gate.

### Shared engine coverage snapshot

On Dec 21, 2026, at main `2e97020`, Omarchy ARM64 hit all **217/217**
instrumented production lines in `crates/core/src/lib.rs` with
`cargo test --locked -p island-core --lib` and Rust 1.100.1 coverage
instrumentation. The whole-file total was **514/515**: the only uncovered
line was a panic used to diagnose an unexpected rejection in a seeded
replay test. That line is part of the test, not the game engine.

A separate run on `nightly-2026-12-18` with
`RUSTFLAGS="-C instrument-coverage -Zcoverage-options=branch"` and matching
LLVM tools hit **94/94** reported production branch outcomes (**116/116**
including tests). Counts come from LLVM's LCOV records before the inline
test module. These numbers describe the instrumented source outcomes,
not every possible path or input. The nightly run is report-only and
does not change the existing stable CI line coverage gate.


An opt-in file-level report on Omarchy ARM64 used Rust nightly
2026-12-18 and its matching LLVM tools, building the `island-core --lib`
tests with `-C instrument-coverage -Z coverage-options=branch`. It measured
112/112 branches (100%) and 457/458 lines (99.78%) in `crates/core/src/lib.rs`,
including inline tests. The one unhit line is the panic that would signal
rejection of a valid replay save. It remains in the denominator. This
does not measure other crates, examples or clients; production builds and
required CI remain on stable Rust.

RustSec and npm audits run in CI. The npm gate blocks high and critical findings. The locked Astro tree currently reports moderate transitive CSS selector advisories via its SVG optimizer. No untrusted SVG, selectors, or server-side rendering participate in this build. Track an upstream fix; do not use a forced downgrade to clear an audit number.

### Curated gameplay mutation check

From the repository root, with the pinned stable Rust compiler and Python 3:

```sh
python3 -B scripts/check-core-mutations.py
```

This compiles the original core tests, then runs them against seven temporary
single-edit variants covering forward direction, jump, protected ground,
placement rollback, invalid block IDs, shared faces and mesh buffer reuse.
A variant counts only if it compiles and a named test fails. Source files in the
checkout stay untouched. This is a bounded local report, not an exhaustive
mutation score or a required CI gate. On Omarchy the first run detected six
of seven; a direct movement test against the camera heading detected the
previously surviving reversed-forward case.

### Reproducing the Linux desktop smoke

On Linux with Sway and Mesa software GL already available, build and run:

```sh
cargo build --locked --release -p ochre-desktop
./scripts/smoke-desktop-linux.sh target/release/ochre-desktop
```

The script starts a private headless Wayland compositor and runs the exact binary
with `--smoke`. Success requires a clean exit and a frame presented through
wgpu's GL backend, with no files written to the isolated game data directory.
This catches window, surface, and pipeline startup failures without using a
desktop session or a player's save. It does not measure performance or verify
pixels, input, hardware graphics, or Windows/macOS runtime behavior.

### Mobile engine boundary

`ochre-mobile` exposes an opaque, single-owner C handle around the same
deterministic Rust game as desktop and web. Swift calls the C ABI directly;
the Kotlin app uses a thin JNI adapter. The C header is
`crates/mobile/include/ochre_mobile.h`. The bridge does not own a render loop,
UI, file paths, or platform permissions. The shell supplies one command per
60 Hz simulation tick and persists the existing OCR1 snapshot off the frame path.
Refresh GPU mesh data on initial load or a successful edit, not every tick.
The bridge reuses a CPU mesh buffer; the shell must consume or copy the borrowed
view before another call and never use it asynchronously.

On a Linux host with a C compiler, `./scripts/verify-mobile-abi.sh` builds a
small C consumer and compares its 600-tick snapshot byte-for-byte with the native
Rust replay. Rust target checks do not establish that an iOS or Android app
links, renders, or runs on a device; those are separate milestones.

### Optional local save RPC

Only the optional server links Axum, the official ConnectRPC Rust runtime, and bundled SQLite. No game client links or needs the server. Binary Protobuf is sufficient for the local Put/Get contract; JSON, compression and TLS are not enabled. The process binds IPv4 loopback only. Requests are capped at 64 KiB and at most one database operation runs at once; its blocking SQLite work stays off the async executor. A missing slot is Not Found, malformed writes are Invalid Argument, and storage errors are not exposed to callers. This is a local integration surface, not authorization for shared or remote saves.

Builds use the checked-in descriptor to avoid requiring a Protobuf compiler on each CI runner. After editing the schema, regenerate the descriptor from the repository root with:

```sh
protoc -I crates/server/proto --include_source_info \
  --descriptor_set_out=crates/server/proto/saves.pb crates/server/proto/saves.proto
```

### Browser spawn visual reference

With the production web build running on loopback and Chromium available:

```sh
node --test web/tests/visual-reference.test.mjs
node web/tests/browser-smoke.mjs --visual-reference
```

Set `TEST_URL` if the preview does not use 127.0.0.1:4321, and include
`PAGES_BASE` if it was set at build time. The test observes the fresh
390×740 SwiftShader canvas before play begins. It compares 60 regional
RGB averages (25 pixels sampled per region) against the tracked spawn
reference; raw pixels stay in memory. Differences up to 4 mean and 24
maximum RGB levels are allowed to tolerate small renderer differences.
This checks broad layout and palette, not DOM, per-pixel fidelity or
real hardware. It is an opt-in report, not a required CI or release gate.

For an intentional visual change, inspect the scene and then use
`--print-visual-reference` to obtain candidate measurements for review.
Do not regenerate the reference just because a check fails.

### Adapter baseline

See [native Rust adapter coverage](adapter-coverage.md) for scoped line
counts, exclusions, and repeatable local commands.

### Isolated desktop resize check

On Linux with the headless desktop smoke prerequisites and `jq`:

```sh
cargo build --locked --release -p ochre-desktop
./scripts/smoke-desktop-linux.sh --resize target/release/ochre-desktop
```

The private compositor floats its test window at creation, finds that
window by the launched process, and requests 640×400 then 1024×640.
The application must present a wgpu surface matching the window at each
size in order and exit cleanly, without creating a save. No keyboard,
real desktop, or screenshots are used. This checks compositor resize and
presentation via software GL, not visual clipping or a physical display.

### Isolated desktop focus and movement check

On Linux with the same private Sway setup, plus Foot, Python 3, a C
compiler, pkg-config, and Wayland client/xkbcommon development files:

```sh
cargo build --locked --release -p ochre-desktop
./scripts/smoke-desktop-linux.sh --focus-input target/release/ochre-desktop
```

An evdev-mapped virtual keyboard drives only the private Wayland seat
and keeps W held while focus moves to a disposable window and back.
F5 saves in a temporary data directory let the check compare player
position before loss of focus, after return, after explicit resume,
and after a fresh press and release. It checks real Linux focus and
keyboard events with an uninstrumented build, not physical hardware,
Windows, macOS, graphics quality, or any visible desktop. Nothing
from the player's normal session is read. The test adds no game
dependencies and is opt-in rather than a new CI gate.

### Diagnosing Chromium startup

The browser harness reports the process exit or missing DevTools endpoint,
plus a bounded tail of Chromium's stderr. A failed startup may get one fresh
temporary profile; a missing executable fails immediately. This is only
a startup retry: boot, replay, rendering, storage and offline failures are
still reported on their first attempt. No browser sandbox flags changed.

```sh
node --test web/tests/chromium-launch.test.mjs
```

For a narrower HUD layout check, run the same binary with
`./scripts/smoke-desktop-linux.sh --palette-layout target/release/ochre-desktop`
(requires Python 3, `grim`, and the existing Wayland virtual keyboard
build prerequisites). It checks all five swatch fills and presses each
material key, confirming that only its border is highlighted. It samples
a one-pixel-high crop of the exact test window at 640×400 and 180×160.
The material row retains its normal scale at 222 framebuffer pixels or
wider and shrinks below that width. Crops are read into memory from a
private compositor, never saved. This is a targeted visual check, not a
whole-window or high-DPI comparison.
