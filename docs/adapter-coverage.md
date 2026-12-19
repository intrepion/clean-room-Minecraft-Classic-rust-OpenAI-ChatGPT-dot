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
