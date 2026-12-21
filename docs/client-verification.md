# Client launch and offline save verification

Evidence reviewed December 21, 2026, at main `e0969fa`. This is an evidence
ledger, not a release gate. A build or engine replay is not a graphical
launch. A hosted renderer or simulator is not a physical display or
physical-device test. Earlier results are linked to their source changes,
not asserted for every later build.

| Client | Verified | Still to verify |
| --- | --- | --- |
| Browser | [Hosted Chromium](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50724151225) exercised terrain, touch emulation, keyboard entry/aim/edit, offline save/reopen and guarded backup restore. [Omarchy redraw probe](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/218) checked the restored camera, mesh upload and exact bytes in headless Chromium/SwiftShader. New emulated touch checks cover [camera control with two fingers](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/252), [overlapping movement holds](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/254), and [mixed input on tab switch](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/256). | Physical phone browsers, Firefox/Safari, and display presentation latency. |
| Linux desktop | Private Wayland [hardware GL startup](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/82), [two-size presentation](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/66), and [keyboard/focus with real F5 saves](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/78). In private software-rendered Wayland, [F7 backup](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/204) checked warning/success text and copied an unsaved edit without touching the normal save. The isolated Linux [F7 retry](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/258), [F5 warning](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/260), and [close recovery](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/262) checks verified visible feedback, exact saves after retry, and preservation of the previous save on explicit discard. | Physical input and a physical display for interactive lifecycle and controller tests. |
| macOS desktop | [Hosted builds and native tests; explicit Metal first frame](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50797886731), including save/backup file checks. | Live input, edit/save, and fresh graphical relaunch on a physical Metal display. |
| Windows desktop | [Hosted builds and native tests; explicit DX12 first frame](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50797886731), including save/backup file checks. | Live input, edit/save, and fresh graphical relaunch on a physical DX12 display. |
| iOS | [Hosted iPhone simulator first frame](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50711381959) and [touch edit persistence](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50711381947). A [fixture-driven confirmation test](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50714805224) tapped Cancel and Replace, checked distinct saves byte-for-byte on relaunch, and verified the input was unchanged. | The actual Files provider selection, export destination and cancellation path. Physical iPhone rendering, input and persistence remain unverified. |
| Android | [Kotlin/JNI replay and dual-ABI test APK](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50719435878) verified exact native bytes and 16 KiB alignment. [Host/offscreen render](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/36) and [host restore storage tests](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/212) did not run the Android app. | A compatible 16 KiB Android runtime is needed to verify first frame, real touch input, picker backup/restore and fresh graphical relaunch. See [issue #55](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/issues/55). |

The optional [localhost save service](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/42) has a real SQLite and ConnectRPC snapshot round trip. Its localhost restart test verifies that two saves survive stopping and relaunching the executable, and that updating one slot leaves the other unchanged. The game clients neither require the server nor sync to it.

A local save that already entered the blocking store operation can still
finish if the caller stops waiting. The adapter test drops the waiting
future, confirms the store stays busy until the operation completes, and
then reads the committed bytes back. This is not a transport-disconnect
or crash test. A caller that times out should read the slot once the store
is available before assuming the write failed.

The [public browser build](https://intrepion.github.io/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/) is separate from native build evidence. The [Pages workflow for the verified touch movement build](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50784272917) succeeded for `3246a25`. The four served assets matched the tested build, and the live browser smoke passed.

To reproduce the Linux lifecycle check with Sway and the Wayland input helper dependencies, build the default release binary and run:

```sh
cargo build --locked --release -p ochre-desktop
scripts/smoke-desktop-linux.sh --save-lifecycle target/release/ochre-desktop
```

This uses private software-rendered Wayland windows and disposable save directories only. Each reopened game writes a fresh F5 snapshot to verify the loaded world. The block fixture starts aimed at nearby terrain and a private virtual pointer sends one real left click; the test requires exactly one solid voxel to become empty.

Use a disposable save for a device follow-up: launch, walk and look, break
one block, let the normal save run, and close/reopen to verify the edit.
For mobile file-picker coverage, export to a local folder, pick the
backup and cancel once (the current island should remain), then pick it
again and confirm. Relaunch and verify the restored terrain. Use a
different edited world for the backup so a stale save cannot appear to
pass. This sequence needs neither a real player save nor an account.

For the next device sessions, use these distinct acceptance checks:

1. **Android runtime:** Start with a verified 16 KiB runtime, install the
   exact test APK, and check the first frame before claiming runtime support.
   Then verify touch, closing/reopening an edit, and the system picker.
2. **iOS Files:** Use the actual provider for export and import, cancel once,
   then confirm a different edited island and verify it after relaunch.
   Track this separately from the fixture-driven test in [issue #171](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/issues/171).
3. **Physical input and display:** On each desktop, check controls, an edit
   and reopen, and gamepad input where available. On a phone, test the actual
   browser touchscreen and app switching. Record the OS, hardware, and exact
   build for each result; hosted and emulated passes do not close these gaps.

A paired desktop [startup report](benchmarks.md#desktop-save-recovery-comparison-2026-12-21)
records launch-to-exit timing and peak memory for the save-recovery change.
It is not a physical first-frame latency or GPU measurement.

The hosted native Windows and macOS jobs also report an experimental DX12 or Metal first-frame result. Treat only an explicit PASS in the run summary as evidence: the probe is report-only and a green job may still have no first frame. No physical hardware, controls or save lifecycle are implied. Do not repeat the Android hosted software-emulator attempt in [PR #34](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/34) without a viable runtime: it did not complete boot. See the [Android instructions](../clients/android/README.md) and [iOS instructions](../clients/ios/README.md) for supported build and simulator workflows.

[Hosted Linux, Windows, and macOS backup probes](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50724151225) each restored and exported the same 55,324 bytes. The report-only probe restores the known browser-parity replay into a disposable profile and exports it again with no graphics or network access. It checks exact bytes, truncated input rejection, and protection of existing saves and exports. It also starts pairs of restore processes against fresh disposable profiles and requires exactly one intact winning snapshot, unchanged source backups, and no temporary files. These results cover local temporary profiles, not direct export to USB or synced mounts or interactive close/reopen. See [how to move a world](../README.md#move-a-world-between-desktop-and-browser).

For desktop-browser controls, run `npm --prefix web run test:smoke -- --desktop-controls` against the local Chromium preview. The report-only check uses Chromium input events with touch emulation off. It verifies real pointer lock, W movement and release, keyboard aiming and break/place before any mouse input, mouse look, pause on pointer release, and fresh input after reentry using isolated local saves. It releases the pointer through the browser API, not the physical Escape key. The same probe delays a real chooser file read, reenters with the mouse, and verifies that confirmation pauses play and releases the pointer. Modified F/G and edit presses in paused menus leave the saved voxels unchanged.

The default Chromium smoke simulates graphics loss after an unsaved edit and checks the restored terrain and exact voxel change. It verifies that a cancelled touch or drag does not resume play, but one deliberate tap does, including after Chromium has suppressed the button's normal click. This is touch emulation, not a physical phone check.

To check a successful offline update, first run `PAGES_BASE=/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/ ./scripts/build-web.sh`, then run `npm --prefix web run test:smoke -- --offline-update` with no `TEST_URL`. The report-only browser check serves two local asset revisions on one origin, confirms the new bundle replaces the old one, and reopens the same edited save offline. It does not deploy or verify an actual Pages rollout.

For the touch browser's pause behavior, run `npm --prefix web run test:smoke -- --touch-background` against a loopback preview. The check uses Chromium touch emulation and a real tab switch while holding touch Forward and keyboard D. It verifies that the game pauses, does not resume by itself, clears both held inputs, and accepts fresh touch and keyboard presses after explicit resume. It does not exercise a physical touchscreen or a mobile OS app switch.

The native Linux `scripts/smoke-desktop-linux.sh --focus-input` probe also checks IJKL aiming, release, and F/G editing. A disposable Wayland keyboard selects each of the five materials, places it in the same cleared voxel, and checks that no other voxel changes. The test leaves a block different from the original and verifies the exact save after a normal close and fresh launch, without pointer input.

On Linux, `scripts/smoke-desktop-linux.sh --target-hud target/release/ochre-desktop`
adds a native reticle check to the isolated keyboard probe. It needs `grim`
and samples a 32×32 crop in memory from the disposable Sway output only.
It verifies the ring on breakable terrain and its absence while paused
and while aiming at the sky. The same input check verifies the exact
edited voxel. This is not a physical display or cross-platform visual test.

Run `scripts/smoke-desktop-linux.sh --mouse-sensitivity target/release/ochre-desktop`
to check the pause setting. It launches the ordinary release app with a
temporary data folder and private compositor. It checks the rendered Normal,
Fast, and Slow labels during F6 cycling, reopens the game to confirm Fast
displays before sending any input, and compares the world save byte-for-byte.
Only the small label crop is read in memory. This is not a physical-device
or mouse-motion test.
