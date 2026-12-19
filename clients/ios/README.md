# Ochre Reach for iOS

The Swift engine adapter calls the same Rust world as desktop and web. It owns
the handle, provides read-only camera values, copies terrain only when requested,
and imports and exports the existing OCR1 snapshots. Keep sessions confined to
the platform thread that drives the simulation. The platform will own controls,
a fixed-step clock, save file placement and lifecycle, and Metal rendering.

## Host conformance check

From the repository root with the existing stable Rust toolchain and a Swift 6
toolchain, run:

```sh
./scripts/verify-swift-binding.sh
```

This compiles Swift against the actual C header and Rust library. It exercises
the camera and mesh, rejects a truncated save, and compares the final save
against the 600-tick native Rust replay. It is not an iOS app build, Metal test,
simulator run, or device test. Those are the next milestones.

## First Metal view

On macOS with Xcode selected, add the simulator target matching the host
(`rustup target add aarch64-apple-ios-sim` for Apple silicon, or
`rustup target add x86_64-apple-ios` for Intel), then build locally:

```sh
./scripts/build-ios-simulator.sh /tmp/OchreReach.app
```

The output shows a static first-person view of the shared terrain. This slice
uses MetalKit redraw-on-demand and uploads the terrain once. It compiles the
small shader at launch for bring-up; move to a bundled Metal library before
measuring production startup. The app restores a local world on launch and saves atomically when entering
the background. An unreadable or invalid existing world is never overwritten.
Touch controls are follow-up work. Hosted CI builds the
simulator bundle and checks that a fresh iPhone simulator shows both terrain
and sky. No screenshot is uploaded or retained. Reproduce the test on a Mac
with an installed iOS simulator runtime:

```sh
python3 scripts/verify-ios-render.py /tmp/OchreReach.app
```

This is a coarse first-frame smoke, not an exact image baseline, physical-device
test, or graphics-performance benchmark.
