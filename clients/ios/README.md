# Ochre Reach for iOS

The Swift engine adapter calls the same Rust world as desktop and web. It owns
the handle, provides read-only camera values, copies terrain only when requested,
and imports and exports the existing OCR1 snapshots. Keep sessions confined to
the platform thread that drives the simulation. The iOS shell owns touch controls, a fixed-step clock, save file placement and lifecycle, and Metal rendering.

## Host conformance check

From the repository root with the existing stable Rust toolchain and a Swift 6
toolchain, run:

```sh
./scripts/verify-swift-binding.sh
```

This compiles Swift against the actual C header and Rust library. It exercises
the camera and mesh, validates touch-input mapping and clock catch-up, rejects a truncated save, and compares the final save
against the 600-tick native Rust replay. It is not an iOS app build, Metal test,
simulator run, or device test.

## iOS Metal client

On macOS with Xcode selected, add the simulator target matching the host
(`rustup target add aarch64-apple-ios-sim` for Apple silicon, or
`rustup target add x86_64-apple-ios` for Intel), then build locally:

```sh
./scripts/build-ios-simulator.sh /tmp/OchreReach.app
```

Drag on the lower-left pad to walk and release to stop. Drag on the right
half of the screen to look around. Movement advances the Rust simulation at
60 Hz and caps catch-up at five ticks. Metal redraws on camera changes,
reusing the terrain buffer while walking and looking. Tap Jump to hop. Aim
with the center crosshair, then tap Break or Place. Tap the button labeled
with the current material to cycle through Ochre, Clay, Chalk, Timber, and
Teal. Each launch starts with Ochre selected; placed blocks are saved in the
world regardless of the selection. A gold ring marks
a breakable block in reach. The Break button exposes the same status to VoiceOver. A successful edit
uploads the updated Rust mesh directly, without making a second Swift vertex
array. It compiles the
small shader at launch for bring-up; move to a bundled Metal library before
measuring production startup. The app restores a local world on launch and saves atomically when entering
the background. An unreadable or invalid existing world is never overwritten.

Tap **Backup** and choose a destination in Files to copy the current world
as `ochre-reach.ocr`. This includes unsaved edits and does not replace the app's
private save. A copy can be restored in the browser or desktop client.
On iOS, tap **Restore**, pick a portable backup in Files, and confirm
**Replace island** after the game validates it. To keep your current island
(including unsaved edits), cancel and use **Backup** first. An unreadable
existing save is protected from replacement. Host conformance verifies the
staged bytes, validation, and atomic save replacement; it does not exercise
a Files provider.
Hosted CI builds the
simulator bundle and checks that a fresh iPhone simulator shows both terrain
and sky. No screenshot is uploaded or retained. Reproduce the test on a Mac
with an installed iOS simulator runtime:

```sh
python3 scripts/verify-ios-render.py /tmp/OchreReach.app
```

This is a coarse first-frame smoke, not an exact image baseline, physical-device
test, or graphics-performance benchmark.

## Edited world fixture

Generate three deterministic snapshots in a fresh directory:

```sh
fixtures="$(mktemp -d)"
./scripts/verify-swift-binding.sh --edit-save-fixture "$fixtures"
```

`before.save` aims at a single clay block. `broken.save` is the expected
background save after Break; `replaced.save` is the expected save after
relaunching, selecting Timber, and tapping Place. The host test uses the real Rust engine and
checks full snapshots, including that 120 ticks of settling don't alter any
other bytes. A successful Place on the stale, unbroken world cannot produce
the expected replacement. These fixtures prepare the simulator lifecycle test;
generating them does not send a touch or background an app.

On macOS with Xcode and an iOS simulator runtime, verify the real buttons
and application lifecycle against those fixtures:

```sh
./scripts/build-ios-simulator.sh /tmp/OchreReach.app
python3 scripts/verify-ios-edit-save.py /tmp/OchreReach.app
```

The test creates a new iPhone simulator and doesn't use any existing device.
It verifies the save after tapping Break and pressing Home, terminates the
game, then relaunches and taps Place. It compares both full saved snapshots.
The Xcode test project builds a placeholder only to generate the XCTest
runner; the script tests the supplied game bundle, not the placeholder.
Temporary saves and test results are discarded. This is separate from the
first-frame check and does not measure performance.


### Optional restore confirmation probe

On a Mac with an installed iPhone simulator runtime, build a separate probe
bundle and run the restore check in a disposable simulator:

```sh
OCHRE_IOS_RESTORE_PROBE=1 ./scripts/build-ios-simulator.sh /tmp/OchreReachRestore.app
python3 scripts/verify-ios-edit-save.py --restore-confirmation /tmp/OchreReachRestore.app
```

The probe starts with a saved island, breaks one block without saving,
and checks that canceling the replacement keeps that edit. It then confirms
a distinct backup and checks every save byte after a fresh launch. It uses
a fixture instead of selecting a file in Files. The fixture hook is compiled
only into explicitly opted-in simulator builds; normal CI and device builds
do not include it.
