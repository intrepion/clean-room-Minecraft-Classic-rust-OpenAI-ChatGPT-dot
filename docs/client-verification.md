# Client launch and offline save verification

Evidence reviewed December 19, 2026. This tracks first-frame and local-save checks, not a release gate. A build or engine replay is not a graphical launch. A successful simulator run is not physical-device verification. Historical runs are tied to the linked changes rather than asserted for every subsequent binary.

| Client | Verified | Not yet verified |
| --- | --- | --- |
| Browser | [Hosted Chromium smoke](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50580265689) exercises the production build on localhost: visible terrain, touch, block edit, saved world and offline reopen. [Desktop export import](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/90), including offline reload, also passed in isolated Chromium on Omarchy. | Physical mobile browser and other browser engines. |
| Linux desktop | Private Wayland [hardware GL startup](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/82), [two-size presentation](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/66), and [keyboard/focus with real F5 saves](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/78). [Backup import and export](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/88) preserve the expected snapshot bytes. The private save lifecycle check verifies that normal close saves player movement and a separate mouse-driven block break without F5. Fresh saves after reopening match the previous snapshots byte for byte. | Physical input and native display hardware for the lifecycle check. |
| macOS desktop | [Hosted native build and tests](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50580265689), including save validation/recovery and release compilation. | A native Metal window, a live edit/save, and graphical relaunch. |
| Windows desktop | [Hosted native build and tests](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50580265689), including save validation/recovery and release compilation. | A native graphical launch, a live edit/save, and graphical relaunch. |
| iOS | [Hosted iPhone simulator](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50500246441) launches the app; real on-screen edit buttons change the world. Going Home, terminating and reopening confirms the previous edit, and a second edit persists to an exact snapshot. | Physical iPhone first frame, input and persistence. |
| Android | [Hosted Kotlin/JNI parity and dual-ABI test APK](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/actions/runs/50522954443), with 16 KiB native library alignment. [Host/offscreen render](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/36) and [save tests](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/39) exercise code without the Android app running. | Launch the APK on a disposable 16 KiB Android runtime, render terrain, press the real edit buttons and verify the save after close/reopen. See [issue #55](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/issues/55); alignment is not device execution. |

The optional [localhost save service](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/42) has a real SQLite and ConnectRPC snapshot round trip; the game clients neither require it nor sync to it. The [current browser deployment](https://intrepion.github.io/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/) is separate from native build evidence.

To reproduce the Linux lifecycle check with Sway and the Wayland input helper dependencies, build the default release binary and run:

```sh
cargo build --locked --release -p ochre-desktop
scripts/smoke-desktop-linux.sh --save-lifecycle target/release/ochre-desktop
```

This uses private software-rendered Wayland windows and disposable save directories only. Each reopened game writes a fresh F5 snapshot to verify the loaded world. The block fixture starts aimed at nearby terrain and a private virtual pointer sends one real left click; the test requires exactly one solid voxel to become empty.

Use separate authorized runtime environments for subsequent macOS, Windows, and Android checks. Do not repeat the Android hosted software-emulator attempt in [PR #34](https://github.com/intrepion/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/pull/34) without a viable runtime: it did not complete boot. See the [Android instructions](../clients/android/README.md) and [iOS instructions](../clients/ios/README.md) for supported build and simulator workflows.
