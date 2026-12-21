# Native Rust adapter coverage

Run from the repository root with the pinned Rust toolchain, its matching
`llvm-tools-preview`, Python 3, and the ordinary desktop compile prerequisites:

```sh
RUSTUP_TOOLCHAIN=1.100.1 python3 -B scripts/report-rust-adapter-coverage.py
```

The helper builds and runs the default-feature native test binaries for
`island-browser`, `ochre-desktop`, `ochre-mobile` and `ochre-server`, then
merges LLVM counters. Compilation and profiles are confined to a disposable
target. By default no game binaries are launched. Compare the same OS, Rust version,
features, and test selection when assessing changes. Use fresh reports for
each source revision.

## Omarchy ARM64 baseline

Rust 1.100.1, source `b07f9c1` plus this report-only tooling, Dec 19, 2026.
Seven native test executables:

| Rust component | Lines hit / instrumented | Line coverage |
| --- | ---: | ---: |
| Browser WASM bridge (host tests) | 114 / 120 | 95.00% |
| Desktop adapter | 382 / 787 | 48.54% |
| Mobile C ABI | 155 / 160 | 96.88% |
| Optional save server | 121 / 168 | 72.02% |

Only authored `crates/<component>/src` files are counted. Inline Rust test
lines are included wherever LLVM reports them; standalone tests, the shared
engine, generated RPC output, build scripts, dependencies and SDK code are
excluded from this particular report. No authored renderer or event-loop
source files are intentionally excluded. Branches are not counted.

This is not JavaScript, WASM runtime, shader, Swift, Kotlin, JNI, or
on-device coverage. Default desktop coverage does not exercise the optional
controller driver or real window/GPU callbacks. The browser smoke, headless
desktop launch, Android host checks and iOS simulator tests are separate
evidence. There is no new CI or merge threshold.

## Optional desktop startup integration coverage

With the existing Linux Sway/software-GL smoke prerequisites:

```sh
RUSTUP_TOOLCHAIN=1.100.1 python3 -B scripts/report-rust-adapter-coverage.py --desktop-smoke
```

The default native test report is unchanged. The extra report launches one
instrumented desktop binary in the private headless compositor. It compares
the source-line sets from the separately exported test and app profiles
rather than merging their potentially different function layouts. This
measures startup, initial mesh upload and presentation, not keyboard or
controller input, resize, loss of focus, a physical GPU, or frame timing.

On Omarchy ARM64 (Rust 1.100.1, Dec 19), the LCOV line-set report measured
377/776 lines from the native tests and 657/776 after adding the one-frame
run. The 280 extra lines were 223 in the renderer and 57 in desktop
startup/event handling. The LCOV export and the summary table above use
different LLVM line accounting, so compare these two LCOV values only
with one another. Neither measurement sets a threshold.

## Omarchy ARM64 refresh (Dec 20, 2026 PST)

Source `53cb310`, Rust 1.100.1, seven native test executables. Run the same
`--desktop-smoke` command above to collect both reports.

| Rust component | Lines hit / instrumented | Line coverage |
| --- | ---: | ---: |
| Browser WASM bridge (host tests) | 146 / 152 | 96.05% |
| Desktop adapter | 918 / 1,408 | 65.20% |
| Mobile C ABI | 162 / 167 | 97.01% |
| Optional save server | 121 / 168 | 72.02% |

In the separate desktop LCOV comparison, the native suites hit 910/1,386
lines (65.66%). Adding the software-rendered first frame brought that to
1,222/1,386 (88.17%). The launch added 312 lines: 230 in `gpu.rs` and 82
in `main.rs`. These are instrumented Linux line counts, not branch
coverage, hardware performance, or a measure of interactive event coverage.

The desktop source and tests grew since the baseline, so compare the
reported counts rather than attributing the percentage change to a
single test. The 164 lines still unhit in the combined report include
paths outside the one-frame workload. The optional resize report below
measures one of those paths. No CI gates changed.

## Optional desktop resize and redraw coverage

With the same Linux prerequisites and `jq`:

```sh
RUSTUP_TOOLCHAIN=1.100.1 python3 -B scripts/report-rust-adapter-coverage.py --desktop-resize
```

This keeps the default and first-frame measurements intact and adds
another run with the same instrumented app in a fresh private compositor.
The smoke requires correctly sized surface presentations at 640×400
and 1024×640, in order, without writing a save. Its profile is combined
by source line, not by summing counters across workloads.

On Omarchy ARM64 (source `a5cebe2` plus this report tooling, Rust 1.100.1,
Dec 20 PST), the extra run added eight lines beyond the tests plus first
frame: seven in `main.rs` and one in `gpu.rs`. The total was
1,230/1,386 (88.74%). This verifies software-GL presentation at both
sizes, not visual clipping, physical display behavior, or branch coverage.

## Optional desktop interactive coverage

With the resize prerequisites, `foot`, and the existing Wayland virtual
keyboard build prerequisites:

```sh
RUSTUP_TOOLCHAIN=1.100.1 python3 -B scripts/report-rust-adapter-coverage.py --desktop-input
```

The command reports the same startup and resize numbers, followed by the
increment from the private focus, keyboard building, and reopen probe.
It requires both behavioral finish markers and one raw profile for each
of the three successfully closed game processes. Missing, extra, or
mismatched profiles fail the report rather than counting partial evidence.

On Omarchy ARM64 (source `2c8557a` plus this report tooling, Rust 1.100.1,
Dec 20 PST), interactive runs added 61 Rust lines: 59 in `main.rs` and
two in `gpu.rs`. Tests plus launch, resize, and input hit 1,291/1,386
lines (93.15%), versus 1,230/1,386 without the input workload. This uses
software GL and virtual input with disposable saves. It does not count
shader or branch coverage, physical controls, or controller-driver
coverage, and is not a benchmark or CI threshold.

## Optional save-server storage error coverage

On Omarchy ARM64 (source `1c27df7` plus the storage-failure fixture, Rust
1.100.1, Dec 20 PST), the default native report reached 135/168 authored
save-server lines (80.36%), up from 121/168. The loopback RPC test rejects
two kinds of damaged stored snapshots and a failed write, verifies the
previous valid save byte-for-byte, then retries successfully after the
fixture removes the failure. The SQLite fixture uses only a disposable
database; it does not simulate physical storage failure or measure
server performance. Branches and CI thresholds are unchanged.

## Optional save-server executable startup coverage

```sh
RUSTUP_TOOLCHAIN=1.100.1 python3 -B scripts/report-rust-adapter-coverage.py --server-startup
```

This adds a separate report for the actual server executable's `main.rs`.
All seven rejected startup processes must exit normally with an error and
produce their own coverage file. The report uses the binary's source map,
not the unit-test executable's, and keeps those raw profiles out of the
default adapter report.

On Omarchy ARM64 (source `e10392c` plus the profile collection,
Rust 1.100.1, Dec 20 PST), the seven rejected starts hit 15/21
instrumented lines in `main.rs`. The ordinary server report stayed at
135/168. Don't add these two counts together. Successful startup and
serving are exercised by the separate restart integration test; its
server processes are stopped externally and are not counted here.

The save adapter's separate contention test holds an active write at a
synchronization point, checks the second write receives the retryable
busy error without changing its slot, then retries after the first
write completes. On Omarchy ARM64 (source `3cf7e11` plus the test, Rust
1.100.1, Dec 20 PST), this reached one additional authored server line:
136/168 (80.95%). The test is not a network load benchmark.


## Optional save-server mutation checks

```sh
RUSTUP_TOOLCHAIN=1.100.1 python3 -B scripts/check-save-mutations.py
```

The report builds committed Cargo sources in a disposable copy, then
introduces one deliberate mistake at a time. On Omarchy ARM64 all three
were detected: an ignored slot update, a wrong response when the store
is busy, and early slot release when the caller stops waiting. A failed
build or missing named test is not counted. This is a targeted check,
not a percentage of all possible regressions or a CI threshold.
