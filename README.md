# Ochre Reach

A clean-room voxel sandbox about building on an ochre island. Wander the terraces, excavate cliffs, or turn the shore into a workshop. There are no recipes, enemies, accounts, or required servers in this slice. The code, procedural scenery, materials, and branding were made for this project, without copying code or assets from Minecraft or Windkiln.

**[Play Ochre Reach in your browser](https://intrepion.github.io/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/)**

## Play locally

Use Rust 1.100.1, the `wasm32-unknown-unknown` target, and Node 26.15.1 (Astro 7.5.2). The browser needs WebGL 2. For native rendering use a supported Metal, Vulkan, Direct3D 12, or OpenGL ES adapter where available.

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-web.sh
npm --prefix web run preview -- --host 127.0.0.1
```

Open the reported localhost URL. Click **Enter island**, use **WASD** to move, the mouse or **arrow keys** to look, **Space** to jump, left/right click or **F/G** to remove/place, and **1–5** to select a material. A ring around the crosshair means it is aimed at a breakable block. Letter bindings use US QWERTY key positions. Pause to set **Look sensitivity** to **Slow**, **Normal**, or **Fast** for mouse or touch aiming. This preference stays in the browser, separate from the world save; it doesn’t change arrow-key aiming. Touch devices get on-screen controls. Tap **Pause** to open the menu without leaving the game. Use **Save** before leaving. Local saves belong to the browser profile and origin, not an account; clearing site data removes them. Use **Backup** to download the current world as `ochre-reach.ocr`, even offline. Downloading does not replace the browser save. Use **Restore backup** on the island’s opening panel to pick an `.ocr` file (or a compatible native `.save` file). The game validates it before asking whether to replace the current world. Canceling, an invalid file, or an unavailable browser save leaves the current world alone. If another tab saved a newer world, the older tab refuses to save or restore over it. Use **Backup** in the older tab before reloading to keep its unsaved work. Once offline assets are ready, the same URL can reload without a network connection. Successful block edits have quiet original sound cues, including offline. Use **Sound** (or **M** while playing) to mute or unmute them. The setting stays in this browser, including offline, when local storage is available. If the browser resets its graphics, play pauses without losing your live island. You can save or download a backup while paused. When graphics return, choose **Enter island** to resume.

```sh
cargo run --locked --release -p ochre-desktop
```

On desktop, **Enter** or a left click starts or resumes play. **Esc** or switching away pauses the game and releases the mouse. Use **WASD** or arrows to move, **Space** to jump, and the mouse or **IJKL** to aim. **F/G** break/place, **1–5** pick a material, and **F5** saves. Press **F6** while paused to cycle mouse sensitivity through Slow, Normal, and Fast. The setting is stored separately from the world and does not change keyboard or controller aim. The crosshair ring marks a breakable block. Letter bindings use US QWERTY key positions. Quitting normally also saves. The desktop client uses winit and raw wgpu. Gameplay and save bytes are shared with the browser; the native and browser renderers are independent. The palette, crosshair, and pause panel are rendered in wgpu, not a desktop widget toolkit.

### If the browser cannot read an old save

A fresh island can still open. Before Save, autosave, or Restore replaces the
unreadable local value, the game keeps an exact copy in this browser's site
storage under `ochre-reach:world:v1:unreadable`. This does not repair the old
save. If storage is full or the recovery slot already holds different data,
the old save stays untouched. Use **Backup** to download the island currently
on screen before reloading. Clearing site data removes both the browser save
and the recovery copy. Keep a downloaded `.ocr` file outside the browser’s
site storage if you want to restore that island after clearing site data.

### Preview a backup on desktop

Open a browser download or a native Ochre Reach snapshot without changing
either the file or the normal desktop save:

```sh
cargo run --locked --release -p ochre-desktop -- --preview-backup "ochre-reach.ocr"
```

You can explore and edit the preview, but those changes are discarded at
exit. Invalid or missing backups stop before a window opens. The matching
Linux headless check is `scripts/smoke-desktop-linux.sh --preview-backup
FILE target/release/ochre-desktop`.

### Restore a backup to the desktop save

Quit the desktop game first. Import a validated browser or native backup
into the normal desktop save slot, then launch the game normally:

```sh
cargo run --locked --release -p ochre-desktop -- --restore-backup "ochre-reach.ocr"
```

The command exits without opening a window. It prints the destination and
leaves the original backup alone. If a save already exists, the command
refuses to replace it and shows where to find it. Move that save somewhere
safe before retrying, or use preview to visit the backup without changing
your current world. Restore requires a filesystem that supports hard links
so it can publish the complete file without overwriting a save.

### Move a world between desktop and browser

If a normal desktop **F5** save shows **Save failed**, the island is still
open. Fix the save destination and press **F5** again to retry. If the
backup folder is writable, you can also try exporting the open island before
closing the game. If saving fails when you close the window, the game
stays paused. Close again to retry, use **F7** to export a backup, or press
**F8** to discard unsaved changes and exit.

While playing on desktop, pause with **Esc** and press **F7** to export the
current island, including unsaved edits. Look for **Backup saved** in the pause
panel. The new `ochre-reach-*.ocr` file is in the `backups` folder next to
`island.save`. This leaves the normal save alone. Read-only previews do not
offer this shortcut. The optional Linux check
`scripts/smoke-desktop-linux.sh --live-backup target/release/ochre-desktop`
tests the rendered messages and exported bytes in a private Wayland session
without saving screen images.

To export the last saved world instead, use:

```sh
cargo run --locked --release -p ochre-desktop -- --export-backup "ochre-reach.ocr"
```

The command runs without opening a window. It leaves the desktop save
alone, refuses to replace an existing backup, and reports a missing or
invalid save instead of exporting a fresh world. Export to a **new file in
a local folder**, then copy the completed `.ocr` file to your other device.
You can copy it to a USB drive even if you cannot export directly there:
[exFAT and FAT32 do not support hard links](https://learn.microsoft.com/en-us/windows/win32/fileio/filesystem-functionality-comparison#functionality),
which desktop export uses to prevent overwriting a backup. If a synced
folder rejects the export, use the same local-first approach.

On the destination, choose **Restore backup** in the browser or use the
[desktop restore command](#restore-a-backup-to-the-desktop-save). Back up
any world you want to keep before replacing it. This is a manual copy,
not sync; later edits stay on the device where you made them.

On iOS or Android, tap **Backup** and choose a destination in the system file
picker to export the current island as an `.ocr` file for desktop or browser.
On Android, the backup is the island as it was when you tapped **Backup**,
including unsaved edits. The normal background autosave still runs when the
picker opens. On iOS or Android, tap **Restore**, choose a backup in the system
file picker, and confirm
**Replace island**. Back up your current world first if you want to keep it.
An unreadable existing save is protected from replacement.

To exercise this transfer in Chromium, build the desktop binary and site,
start the site preview on loopback, and use an isolated save directory
(Linux example):

```sh
scratch=$(mktemp -d)
(
  trap 'rm -rf -- "$scratch"' EXIT
  export XDG_DATA_HOME="$scratch/data"
  cargo run --locked --release -p island-core --example replay -- --bytes >"$scratch/replay.ocr"
  target/release/ochre-desktop --restore-backup "$scratch/replay.ocr"
  target/release/ochre-desktop --export-backup "$scratch/native.ocr"
  TEST_URL=http://127.0.0.1:4321/ TEST_NATIVE_BACKUP="$scratch/native.ocr" npm --prefix web run test:smoke
)
```

Use the preview's full subpath in `TEST_URL` if built with `PAGES_BASE`.
The smoke test uses a fresh browser profile and checks the actual restore
file chooser, confirmation, and byte-identical save after an offline reload.

### Optional desktop controller

```sh
cargo run --locked --release -p ochre-desktop --features gamepad
```

Left stick walks, right stick looks, the bottom face button jumps, left/right triggers break/place, and the bumpers cycle materials. The controller’s Start/Menu button starts, pauses, and resumes without grabbing the mouse. Center the sticks and release the buttons after connecting or returning to the game before trying fresh input. Keyboard and mouse still work. Movement is directional, not variable speed. On Linux, compiling this option requires `pkg-config` and the libudev development files, and the session must already have access to the controller. The default build does not include the controller backend.

## Optional local save server

The game clients still save locally. To try the separate Axum/ConnectRPC server with a SQLite database:

```sh
cargo run --locked --release -p ochre-server -- ./ochre-saves.sqlite 8080
```

The server binds only to `127.0.0.1`. It accepts binary ConnectRPC calls using [the save schema](crates/server/proto/saves.proto). It has no accounts, TLS, or cloud sync; don't forward its port. Run `cargo test --locked -p ochre-server` to exercise the SQLite store and an actual localhost round trip.

## Verify

See [client verification](docs/client-verification.md) for launch, input and offline-save evidence by platform, including what still needs a live runtime.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
node scripts/verify-replay.mjs
npm --prefix web run test:smoke
```

Run the browser smoke against the built local preview. Set `CHROMIUM` if the executable is not named `chromium`, or `TEST_URL` for a different localhost port or base. Run the replay check after the WASM build. See [architecture](docs/architecture.md), [benchmarks](docs/benchmarks.md), and [glossary](docs/glossary.md).

GitHub Actions builds the browser client and Windows/macOS/Linux desktop clients. The web client deploys to GitHub Pages from main. No runtime backend is required for the web client.
