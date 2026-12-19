# Native Rust adapter coverage

Run from the repository root with the pinned Rust toolchain, its matching
`llvm-tools-preview`, Python 3, and the ordinary desktop compile prerequisites:

```sh
RUSTUP_TOOLCHAIN=1.100.1 python3 -B scripts/report-rust-adapter-coverage.py
```

The helper builds and runs the default-feature native test binaries for
`island-browser`, `ochre-desktop`, `ochre-mobile` and `ochre-server`, then
merges LLVM counters. Compilation and profiles are confined to a disposable
target. The game binaries are not launched. Compare the same OS, Rust version,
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
