# Android engine binding

The Kotlin session owns one Rust game via JNI and the same C ABI used by iOS.
Keep each session on one thread and close it when done. The bridge adds no
third-party libraries. Movement, collision, edits and snapshots still belong
to the Rust engine. A snapshot is copied across JNI only when saving or loading,
not during simulation ticks. A renderer can reuse its six-float camera
array and refresh its direct, owned XYZ/RGB terrain buffer only when the world
changes. No Rust mesh pointer survives the JNI call.

From the repository root, on Linux with Rust, a C compiler, JDK 25 and Kotlin:

```sh
./scripts/verify-kotlin-binding.sh
```

The test runs JNI with the JVM's native-call checks enabled. It verifies
snapshot round trips, invalid input, session closure, and block edits, then
compares all 55,324 bytes of a 600-tick replay against the native Rust result.

## Test APK

On a supported Android NDK host with JDK 25, a Kotlin compiler, Android SDK
Platform 37.0, Build Tools 37.0.0, and NDK 30.0.16248370:

```sh
export ANDROID_HOME=/path/to/android/sdk
export JAVA_HOME=/path/to/jdk-25
rustup target add aarch64-linux-android x86_64-linux-android
./scripts/build-android-apk.sh /tmp/OchreReach-test.apk
```

The build uses the official SDK commands directly. It installs nothing and
creates a fresh disposable test key, not a distributable release signature.
It verifies that the final signed APK contains both uncompressed native
libraries and checks their ELF and APK alignment against the
[Android 16 KiB guidance](https://developer.android.com/guide/practices/page-sizes).
The activity shows the shared Rust island using Android OpenGL ES 3. The static
view uploads one terrain buffer per context and redraws on demand. Drag on
the left to walk and drag on the right to look. Movement runs at 60 fixed
ticks per second with bounded catch-up, stops on touch release, and clears
on focus loss or pause. Jump starts a jump on the next simulation tick. Aim
with the crosshair, then use Break or Place. Tap the selected material to
cycle through Ochre, Clay, Chalk, Timber, and Teal (Sea glass on the web).
Each launch starts with Ochre selected; the world retains placed blocks.
A ring and the Break
button’s accessibility state mark a breakable block in reach. The target
updates after edits even if you do not move. Successful edits refresh
the terrain buffer; camera movement does not. A runtime test on a 16 KiB
Android system is separate. If you leave the app after moving or editing,
it atomically replaces the local save in private app storage. It restores that
save on launch and preserves unreadable or malformed files rather than
overwriting them.

On Linux with EGL/GLES development headers and Mesa, this exercises the exact
Android shader sources and shared world mesh offscreen in both orientations:

```sh
./scripts/verify-android-terrain.sh
```

The host test checks for both sky and terrain pixels. It does not launch the
APK or exercise Android surface callbacks.

## Runtime check on a disposable 16 KiB emulator

Use a booted, personal-data-free Android emulator and the exact test APK from
the build above. The command refuses physical devices, non-16-KiB systems,
and emulators already containing Ochre Reach. It installs the APK, requires
both visible sky and terrain while the app is foregrounded, force-stops it,
then checks another launch. It samples frames in memory and removes only the
fresh test install. This does not test touch input or save persistence.

```sh
python3 -B scripts/test-android-runtime.py
python3 -B scripts/android_runtime.py --serial emulator-5554 --disposable /tmp/OchreReach-test.apk
```

Use the exact serial shown by `adb devices`. An Android runtime result must
come from the second command; parser tests and the host EGL check do not count.


### Portable backups

Tap **Backup** to export the current island, including unsaved edits, to a
destination you choose. To import a backup, tap **Restore**, select an
`.ocr` file in the system picker, then confirm **Replace island**. Back up
the old world first if you want to keep it. Cancellation or a failed
replacement leaves the current world in place. Picker activity can still
trigger the normal background autosave. The picker uses a one-time read
grant; the game does not retain access to the selected file.

The host Kotlin/JNI test covers validation and replacement. It does not
exercise the Android picker, confirmation dialog, or redraw on a device.
