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
