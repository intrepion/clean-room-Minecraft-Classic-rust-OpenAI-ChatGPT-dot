# Android engine binding

The Kotlin session owns one Rust game via JNI and the same C ABI used by iOS.
Keep each session on one thread and close it when done. The bridge adds no
third-party libraries. Movement, collision, edits and snapshots still belong
to the Rust engine. A snapshot is copied across JNI only when saving or loading,
not during simulation ticks.

From the repository root, on Linux with Rust, a C compiler, JDK 25 and Kotlin:

```sh
./scripts/verify-kotlin-binding.sh
```

The test runs JNI with the JVM's native-call checks enabled. It verifies
snapshot round trips, invalid input, session closure, and block edits, then
compares all 55,324 bytes of a 600-tick replay against the native Rust result.

This step does not produce an APK or use an Android runtime. Android NDK
linking, an app entry point, terrain rendering, and device controls are
separate steps.
