#[cfg(any(feature = "gamepad", test))]
mod gamepad;
mod gpu;
#[cfg(any(feature = "input-timing", test))]
mod input_timing;

use gpu::Gpu;
use island_core::{Block, Edit, Game};
use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, ModifiersState, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

const STEP: Duration = Duration::from_nanos(16_666_667);
const KEYBOARD_LOOK_STEP: i32 = 8;
const BLOCKS: [Block; 5] = [
    Block::Ochre,
    Block::Clay,
    Block::Chalk,
    Block::Timber,
    Block::Teal,
];
#[cfg(feature = "gamepad")]
const PAUSED_POLL: Duration = Duration::from_millis(32);
const MAX_SAVE: u64 = 8 * 1024 * 1024;

fn save_path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    }?;
    base.is_absolute()
        .then(|| base.join("Ochre Reach/island.save"))
}
fn load_game(path: &Path) -> Option<Game> {
    let mut data = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_SAVE + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() as u64 > MAX_SAVE {
        return None;
    }
    Game::load(&data)
}
fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    write_save(path, data, true)
}

fn write_save(path: &Path, data: &[u8], replace_existing: bool) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing save folder"))?;
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    fs::create_dir_all(parent)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let tmp = parent.join(format!(".island-{}-{stamp}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let prepared = f.write_all(data).and_then(|()| f.sync_all());
    drop(f);
    let result = prepared.and_then(|()| {
        if replace_existing {
            fs::rename(&tmp, path)
        } else {
            // Publish a complete save, but never replace a destination that appeared
            // while preparing it. A separate existence check would race.
            fs::hard_link(&tmp, path)
        }
    });
    if result.is_err() || !replace_existing {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn verify_backup(path: &Path) -> io::Result<Game> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Backup must be a regular file",
        ));
    }
    load_game(path).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Backup is not a valid Ochre Reach world",
        )
    })
}

fn restore_backup(backup: &Path, destination: &Path) -> io::Result<()> {
    let game = verify_backup(backup)?;
    write_save(destination, &game.save(), false).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(
                error.kind(),
                format!(
                    "Desktop save already exists at {}. Move it aside before restoring.",
                    destination.display()
                ),
            )
        } else {
            error
        }
    })
}

fn export_backup(save: &Path, destination: &Path) -> io::Result<()> {
    let game = verify_backup(save)?;
    write_save(destination, &game.save(), false).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(
                error.kind(),
                format!(
                    "Backup already exists at {}. Choose another file.",
                    destination.display()
                ),
            )
        } else {
            error
        }
    })
}

const RESIZE_SMOKE_SIZES: [(u32, u32); 2] = [(640, 400), (1024, 640)];

#[derive(Default)]
struct ResizeSmoke {
    ready: bool,
    rendered: usize,
}

impl ResizeSmoke {
    fn frame(&mut self, window: (u32, u32), surface: (u32, u32)) {
        if window != surface {
            return;
        }
        if !self.ready {
            self.ready = true;
            println!("desktop resize smoke: ready");
        } else if RESIZE_SMOKE_SIZES.get(self.rendered) == Some(&surface) {
            self.rendered += 1;
            println!(
                "desktop resize smoke: presented {}x{}",
                surface.0, surface.1
            );
        }
    }

    fn done(&self) -> bool {
        self.rendered == RESIZE_SMOKE_SIZES.len()
    }
}

#[derive(Debug, Default)]
struct Launch {
    backup: Option<PathBuf>,
    restore: Option<PathBuf>,
    export: Option<PathBuf>,
    smoke: bool,
    hardware_gl_smoke: bool,
    resize_smoke: bool,
    #[cfg(feature = "input-timing")]
    input_timing: bool,
}

impl Launch {
    fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, &'static str> {
        let mut result = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--smoke") if !result.smoke => result.smoke = true,
                Some("--smoke-hardware-gl") if !result.smoke && cfg!(target_os = "linux") => {
                    result.smoke = true;
                    result.hardware_gl_smoke = true;
                }
                Some("--smoke-resize") if !result.smoke => {
                    result.smoke = true;
                    result.resize_smoke = true;
                }
                #[cfg(feature = "input-timing")]
                Some("--input-timing") if !result.smoke => {
                    result.smoke = true;
                    result.input_timing = true;
                }
                #[cfg(all(target_os = "linux", feature = "input-timing"))]
                Some("--hardware-gl-input-timing") if !result.smoke => {
                    result.smoke = true;
                    result.hardware_gl_smoke = true;
                    result.input_timing = true;
                }
                Some("--preview-backup" | "--restore-backup" | "--export-backup")
                    if result.backup.is_none()
                        && result.restore.is_none()
                        && result.export.is_none() =>
                {
                    let path = args.next().ok_or("Backup option needs a file path")?;
                    if path.is_empty() || path.to_str().is_some_and(|value| value.starts_with("--"))
                    {
                        return Err("Backup option needs a file path");
                    }
                    let path = Some(PathBuf::from(path));
                    match arg.to_str() {
                        Some("--restore-backup") => result.restore = path,
                        Some("--export-backup") => result.export = path,
                        _ => result.backup = path,
                    }
                }
                _ => {
                    return Err(
                        "Usage: ochre-desktop [--preview-backup FILE | --restore-backup FILE | --export-backup FILE] [--smoke | --smoke-resize]",
                    );
                }
            }
        }
        if (result.restore.is_some() || result.export.is_some()) && result.smoke {
            return Err("Backup import and export cannot be used with a diagnostic mode");
        }
        Ok(result)
    }

    fn open_world(&self) -> io::Result<(Game, Option<PathBuf>)> {
        let Some(path) = &self.backup else {
            return Ok(startup_game(if self.smoke { None } else { save_path() }));
        };
        // Never save to the imported backup or the normal local save in this mode.
        Ok((verify_backup(path)?, None))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MouseSpeed {
    Slow = 0,
    #[default]
    Normal = 1,
    Fast = 2,
}

impl MouseSpeed {
    fn load(path: &Path) -> Self {
        let mut bytes = Vec::with_capacity(2);
        if fs::File::open(path)
            .and_then(|file| file.take(2).read_to_end(&mut bytes))
            .is_err()
        {
            return Self::default();
        }
        match bytes.as_slice() {
            b"0" => Self::Slow,
            b"2" => Self::Fast,
            _ => Self::Normal,
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Slow => Self::Normal,
            Self::Normal => Self::Fast,
            Self::Fast => Self::Slow,
        }
    }

    fn multiplier(self) -> f64 {
        match self {
            Self::Slow => 0.5,
            Self::Normal => 1.0,
            Self::Fast => 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum BackupStatus {
    #[default]
    Ready = 1,
    Saved = 2,
    Failed = 3,
}

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveWarning {
    None,
    Manual,
    Close,
}

struct App {
    game: Game,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    path: Option<PathBuf>,
    keys: HashSet<KeyCode>,
    modifiers: ModifiersState,
    selected: usize,
    paused: bool,
    captured: bool,
    mouse_speed: MouseSpeed,
    mouse_remainder: [f64; 2],
    sensitivity_path: Option<PathBuf>,
    focused: bool,
    occluded: bool,
    dirty: bool,
    next: Instant,
    jump: bool,
    #[cfg(feature = "gamepad")]
    controller: Option<gamepad::Controller>,
    smoke: bool,
    hardware_gl_smoke: bool,
    resize_smoke: Option<ResizeSmoke>,
    #[cfg(feature = "input-timing")]
    input_timing: Option<input_timing::Probe>,
    backup_preview: bool,
    backup_status: BackupStatus,
    save_warning: SaveWarning,
    frames: u32,
    smoke_deadline: Instant,
    error: Option<String>,
}
impl App {
    fn pause(&mut self) {
        self.dirty |= !self.paused;
        self.paused = true;
        self.captured = false;
        self.mouse_remainder = [0.0; 2];
        self.keys.clear();
        #[cfg(feature = "input-timing")]
        if let Some(check) = &mut self.input_timing {
            check.clear();
        }
        self.jump = false;
        #[cfg(feature = "gamepad")]
        if let Some(controller) = &mut self.controller {
            controller.interrupt();
        }
        if let Some(w) = &self.window {
            let _ = w.set_cursor_grab(CursorGrabMode::None);
            w.set_cursor_visible(true);
        }
    }
    fn capture(&mut self) {
        if let Some(w) = &self.window
            && w.set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined))
                .is_ok()
        {
            self.captured = true;
            w.set_cursor_visible(false);
        }
    }
    fn resume_from(&mut self, now: Instant, capture_mouse: bool) {
        if !self.focused || self.occluded || !self.paused {
            return;
        }
        self.paused = false;
        self.backup_status = BackupStatus::Ready;
        #[cfg(feature = "gamepad")]
        if let Some(controller) = &mut self.controller {
            controller.interrupt();
        }
        self.next = now;
        self.dirty = true;
        if capture_mouse {
            self.capture();
        }
    }

    fn resume(&mut self) {
        self.resume_from(Instant::now(), true);
    }

    #[cfg(any(feature = "gamepad", test))]
    fn controller_menu(&mut self, now: Instant) {
        if self.paused {
            self.resume_from(now, false);
        } else {
            self.pause();
        }
    }

    fn controller_ready(&self) -> bool {
        #[cfg(feature = "gamepad")]
        {
            self.controller.is_some()
        }
        #[cfg(not(feature = "gamepad"))]
        {
            false
        }
    }

    fn focus(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.modifiers = ModifiersState::empty();
            self.pause();
        }
    }

    fn occlude(&mut self, occluded: bool) {
        self.occluded = occluded;
        if occluded {
            self.pause();
        } else {
            self.dirty = true;
        }
    }

    fn can_tick(&self) -> bool {
        self.focused && !self.occluded && !self.paused
    }

    fn key(&mut self, key: KeyCode, state: ElementState, repeat: bool) {
        if state == ElementState::Released {
            self.keys.remove(&key);
            return;
        }
        // A key held through pause must not become fresh movement on resume.
        if repeat || !self.focused || self.occluded {
            return;
        }
        if matches!(
            key,
            KeyCode::KeyI
                | KeyCode::KeyJ
                | KeyCode::KeyK
                | KeyCode::KeyL
                | KeyCode::KeyF
                | KeyCode::KeyG
                | KeyCode::F6
                | KeyCode::F7
        ) && (self.modifiers.control_key()
            || self.modifiers.alt_key()
            || self.modifiers.super_key())
        {
            return;
        }
        match key {
            KeyCode::Escape => self.pause(),
            KeyCode::Enter if self.paused => self.resume(),
            KeyCode::F5 => {
                let warning = if self.persist() {
                    SaveWarning::None
                } else if self.save_warning == SaveWarning::Close {
                    SaveWarning::Close
                } else {
                    SaveWarning::Manual
                };
                self.dirty |= warning != self.save_warning;
                self.save_warning = warning;
            }
            KeyCode::F6 if self.paused => {
                self.mouse_speed = self.mouse_speed.next();
                self.dirty = true;
                if let Some(path) = &self.sensitivity_path
                    && let Err(error) = atomic_write(path, &[b'0' + self.mouse_speed as u8])
                {
                    eprintln!("Could not save mouse sensitivity: {error}");
                }
            }
            KeyCode::F6 => (),
            KeyCode::F7 if self.paused && !self.modifiers.shift_key() => self.export_current(),
            KeyCode::F7 => (),
            _ if self.paused => (),
            KeyCode::Space => self.jump = true,
            KeyCode::KeyF => self.dirty |= self.game.edit(Edit::Break),
            KeyCode::KeyG => self.dirty |= self.game.edit(Edit::Place(BLOCKS[self.selected])),
            KeyCode::Digit1
            | KeyCode::Digit2
            | KeyCode::Digit3
            | KeyCode::Digit4
            | KeyCode::Digit5 => {
                self.selected = match key {
                    KeyCode::Digit1 => 0,
                    KeyCode::Digit2 => 1,
                    KeyCode::Digit3 => 2,
                    KeyCode::Digit4 => 3,
                    _ => 4,
                };
                self.dirty = true;
            }
            _ => {
                let _fresh = self.keys.insert(key);
                #[cfg(feature = "input-timing")]
                if _fresh
                    && matches!(key, KeyCode::KeyW | KeyCode::KeyS)
                    && let Some(check) = &mut self.input_timing
                {
                    check.accept(Instant::now());
                }
            }
        }
    }

    fn mouse_motion(&mut self, x: f64, y: f64) {
        if !self.captured || !self.can_tick() || !x.is_finite() || !y.is_finite() {
            return;
        }
        let mut whole = [0; 2];
        for ((remainder, integer), delta) in
            self.mouse_remainder.iter_mut().zip(&mut whole).zip([x, y])
        {
            let scaled =
                delta.round().clamp(-8192.0, 8192.0) * self.mouse_speed.multiplier() + *remainder;
            *integer = scaled.trunc() as i32;
            *remainder = scaled.fract();
        }
        if whole != [0; 2] {
            self.game.look(whole[0], whole[1]);
            self.dirty = true;
        }
    }

    fn keyboard_look(&mut self) {
        let held = |key| i32::from(self.keys.contains(&key));
        let dx = KEYBOARD_LOOK_STEP * (held(KeyCode::KeyL) - held(KeyCode::KeyJ));
        let dy = KEYBOARD_LOOK_STEP * (held(KeyCode::KeyK) - held(KeyCode::KeyI));
        if dx != 0 || dy != 0 {
            self.game.look(dx, dy);
        }
    }

    fn export_current(&mut self) {
        let Some(parent) = self.path.as_deref().and_then(Path::parent) else {
            return;
        };
        let result = (|| -> io::Result<PathBuf> {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos();
            let path = parent
                .join("backups")
                .join(format!("ochre-reach-{stamp}.ocr"));
            write_save(&path, &self.game.save(), false)?;
            Ok(path)
        })();
        self.backup_status = match result {
            Ok(path) => {
                println!("Exported desktop backup: {}", path.display());
                BackupStatus::Saved
            }
            Err(error) => {
                eprintln!("Could not export desktop backup: {error}");
                BackupStatus::Failed
            }
        };
        self.dirty = true;
    }

    fn persist(&self) -> bool {
        if let Some(p) = &self.path
            && let Err(e) = atomic_write(p, &self.game.save())
        {
            eprintln!("Could not save island: {e}");
            return false;
        }
        true
    }
    fn stop(&mut self, e: &ActiveEventLoop, message: impl Into<String>) {
        self.error = Some(message.into());
        e.exit();
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attr = Window::default_attributes()
            .with_title(if self.backup_preview {
                "Ochre Reach | Backup preview · Read only"
            } else {
                "Ochre Reach | WASD · IJKL Aim · F/G Build · F5 Save"
            })
            .with_inner_size(winit::dpi::LogicalSize::new(1000.0, 680.0));
        let w = match e.create_window(attr) {
            Ok(w) => Arc::new(w),
            Err(err) => return self.stop(e, err.to_string()),
        };
        match pollster::block_on(Gpu::new(
            w.clone(),
            e.owned_display_handle(),
            self.hardware_gl_smoke,
        )) {
            Ok(g) => {
                self.window = Some(w);
                self.gpu = Some(g);
                self.dirty = true;
            }
            Err(err) => self.stop(e, err.to_string()),
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(w) = self.window.as_ref().filter(|w| w.id() == id).cloned() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                if self.smoke || self.persist() {
                    e.exit();
                } else {
                    self.pause();
                    self.save_warning = SaveWarning::Close;
                    self.dirty = true;
                }
            }
            WindowEvent::Focused(active) => self.focus(active),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::Occluded(active) => self.occlude(active),
            WindowEvent::Resized(p) => {
                if let Some(g) = &mut self.gpu {
                    g.resize(p.width, p.height);
                }
                self.dirty = true;
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return;
                };
                if !is_synthetic
                    && key == KeyCode::F8
                    && event.state == ElementState::Pressed
                    && !event.repeat
                    && self.focused
                    && !self.occluded
                    && self.paused
                    && self.modifiers.is_empty()
                    && self.save_warning == SaveWarning::Close
                {
                    e.exit();
                } else if !is_synthetic || event.state == ElementState::Released {
                    self.key(key, event.state, event.repeat);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                if !self.focused || self.occluded {
                    return;
                }
                if self.paused {
                    if button == MouseButton::Left {
                        self.resume();
                    }
                    return;
                }
                if !self.captured {
                    self.capture();
                    return;
                }
                let action = match button {
                    MouseButton::Left => Edit::Break,
                    MouseButton::Right => Edit::Place(BLOCKS[self.selected]),
                    _ => return,
                };
                self.dirty |= self.game.edit(action);
            }
            WindowEvent::RedrawRequested => {
                let size = w.inner_size();
                if self.occluded || size.width == 0 || size.height == 0 {
                    return;
                }
                // The isolated smoke can also render the optional hint without
                // opening a real controller device.
                let controller_ready =
                    self.controller_ready() || (self.smoke && cfg!(feature = "gamepad"));
                if let Some(g) = &mut self.gpu {
                    let pause = self.paused.then_some(gpu::PauseHud {
                        controller_ready,
                        mouse_speed: self.mouse_speed as u8,
                        backup_status: self.path.as_ref().map_or(0, |_| self.backup_status as u8),
                    });
                    match g.draw(&w, &self.game, self.selected, pause, self.save_warning) {
                        Ok(Some(surface)) => {
                            self.frames += 1;
                            #[cfg(feature = "input-timing")]
                            if let Some(check) = &mut self.input_timing {
                                if self.frames == 1 {
                                    println!(
                                        "desktop input timing: ready {}x{}",
                                        surface.0, surface.1
                                    );
                                }
                                if let Some(elapsed) = check.submitted(Instant::now()) {
                                    println!(
                                        "desktop input timing: sample_ns {}",
                                        elapsed.as_nanos()
                                    );
                                }
                                return;
                            }
                            if let Some(check) = &mut self.resize_smoke {
                                check.frame((size.width, size.height), surface);
                                if check.done() {
                                    e.exit();
                                }
                            } else if self.smoke {
                                println!("desktop smoke: presented one frame");
                                e.exit();
                            }
                        }
                        Ok(None) => self.dirty = true,
                        Err(err) => self.stop(e, err.to_string()),
                    }
                }
            }
            _ => {}
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, ev: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (x, y) } = ev {
            self.mouse_motion(x, y);
        }
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        let now = Instant::now();
        if self.smoke && now >= self.smoke_deadline {
            self.stop(e, "Desktop smoke did not finish before its deadline");
            return;
        }
        if self.can_tick() {
            if now.saturating_duration_since(self.next) > STEP * 5 {
                self.next = now;
            }
            while now >= self.next {
                let before = self.game.camera();
                #[cfg(feature = "gamepad")]
                let pad = self
                    .controller
                    .as_mut()
                    .map_or_else(gamepad::Input::default, gamepad::Controller::poll);
                #[cfg(feature = "gamepad")]
                if pad.toggle_pause {
                    self.controller_menu(now);
                    self.next = now + PAUSED_POLL;
                    break;
                }
                self.keyboard_look();
                let pressed = |a, b| i32::from(self.keys.contains(&a) || self.keys.contains(&b));
                #[cfg(feature = "gamepad")]
                let ([side, ahead], jump) = {
                    if pad.look != [0; 2] {
                        self.game.look(pad.look[0], pad.look[1]);
                    }
                    if pad.material != 0 {
                        self.selected = (self.selected as i32 + pad.material)
                            .rem_euclid(BLOCKS.len() as i32)
                            as usize;
                        self.dirty = true;
                    }
                    (pad.walk, pad.jump)
                };
                #[cfg(not(feature = "gamepad"))]
                let (side, ahead, jump) = (0, 0, false);
                self.game.tick(
                    side + pressed(KeyCode::KeyD, KeyCode::ArrowRight)
                        - pressed(KeyCode::KeyA, KeyCode::ArrowLeft),
                    ahead + pressed(KeyCode::KeyW, KeyCode::ArrowUp)
                        - pressed(KeyCode::KeyS, KeyCode::ArrowDown),
                    std::mem::take(&mut self.jump) || jump,
                );
                #[cfg(feature = "gamepad")]
                match pad.edit {
                    -1 => self.dirty |= self.game.edit(Edit::Break),
                    1 => self.dirty |= self.game.edit(Edit::Place(BLOCKS[self.selected])),
                    _ => {}
                }
                let after = self.game.camera();
                #[cfg(feature = "input-timing")]
                if (before[0] != after[0] || before[2] != after[2])
                    && (self.keys.contains(&KeyCode::KeyW) || self.keys.contains(&KeyCode::KeyS))
                    && let Some(check) = &mut self.input_timing
                {
                    check.moved();
                }
                self.dirty |= before != after;
                self.next += STEP;
            }
            e.set_control_flow(ControlFlow::WaitUntil(self.next));
        } else {
            e.set_control_flow(if self.smoke {
                ControlFlow::WaitUntil(self.smoke_deadline)
            } else {
                ControlFlow::Wait
            });
            #[cfg(feature = "gamepad")]
            if self.focused
                && !self.occluded
                && let Some(controller) = &mut self.controller
            {
                if now >= self.next {
                    self.next = now + PAUSED_POLL;
                    if controller.poll().toggle_pause {
                        self.controller_menu(now);
                    }
                }
                e.set_control_flow(ControlFlow::WaitUntil(self.next));
            }
        }
        if self.dirty
            && !self.occluded
            && let Some(w) = &self.window
        {
            self.dirty = false;
            w.request_redraw();
        }
    }
}
fn startup_game(mut path: Option<PathBuf>) -> (Game, Option<PathBuf>) {
    let game = path.as_deref().and_then(load_game).unwrap_or_else(|| {
        if let Some(p) = &path
            && !matches!(fs::metadata(p), Err(e) if e.kind() == io::ErrorKind::NotFound)
        {
            eprintln!("Existing save could not be read. Saving is disabled to preserve it.");
            path = None;
        }
        Game::new(20261219)
    });
    (game, path)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let launch = Launch::parse(std::env::args_os().skip(1)).map_err(io::Error::other)?;
    if let Some(backup) = &launch.restore {
        let destination = save_path().ok_or_else(|| io::Error::other("No desktop save folder"))?;
        restore_backup(backup, &destination)?;
        println!("Restored desktop save: {}", destination.display());
        return Ok(());
    }
    if let Some(destination) = &launch.export {
        let source = save_path().ok_or_else(|| io::Error::other("No desktop save folder"))?;
        export_backup(&source, destination)?;
        println!("Exported desktop backup: {}", destination.display());
        return Ok(());
    }
    let (game, path) = launch.open_world()?;
    let mut app = new_app(game, path, launch.smoke);
    app.hardware_gl_smoke = launch.hardware_gl_smoke;
    app.backup_preview = launch.backup.is_some();
    if !app.smoke && !app.backup_preview {
        app.sensitivity_path = save_path().map(|path| path.with_file_name("mouse-sensitivity"));
        if let Some(path) = &app.sensitivity_path {
            app.mouse_speed = MouseSpeed::load(path);
        }
    }
    if app.backup_preview && app.smoke {
        println!("desktop smoke: loaded read-only backup");
    }
    if launch.resize_smoke {
        app.resize_smoke = Some(ResizeSmoke::default());
    }
    #[cfg(feature = "input-timing")]
    if launch.input_timing {
        app.input_timing = Some(input_timing::Probe::default());
        app.smoke_deadline = Instant::now() + Duration::from_secs(20);
    }
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(e) = app.error {
        return Err(e.into());
    }
    if app.resize_smoke.is_some_and(|resize| !resize.done()) {
        return Err("Desktop resize smoke exited before both sizes presented".into());
    }
    if launch.smoke && app.frames == 0 {
        return Err("Desktop smoke exited without drawing".into());
    }
    Ok(())
}

fn new_app(game: Game, path: Option<PathBuf>, smoke: bool) -> App {
    let now = Instant::now();
    App {
        game,
        path,
        window: None,
        gpu: None,
        keys: HashSet::new(),
        modifiers: ModifiersState::empty(),
        selected: 0,
        paused: true,
        captured: false,
        mouse_speed: MouseSpeed::default(),
        mouse_remainder: [0.0; 2],
        sensitivity_path: None,
        focused: false,
        occluded: false,
        dirty: true,
        next: now,
        jump: false,
        #[cfg(feature = "gamepad")]
        controller: if smoke {
            None
        } else {
            gamepad::Controller::new()
                .inspect_err(|error| eprintln!("Controller unavailable: {error}"))
                .ok()
        },
        smoke,
        hardware_gl_smoke: false,
        resize_smoke: None,
        #[cfg(feature = "input-timing")]
        input_timing: None,
        backup_preview: false,
        backup_status: BackupStatus::Ready,
        save_warning: SaveWarning::None,
        frames: 0,
        smoke_deadline: now + Duration::from_secs(10),
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_FOLDER_ID: AtomicUsize = AtomicUsize::new(0);

    struct TestFolder(PathBuf);
    impl TestFolder {
        fn new() -> io::Result<Self> {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos();
            // Parallel tests can observe the same clock value.
            let id = TEST_FOLDER_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "ochre-reach-save-test-{}-{stamp}-{id}",
                std::process::id()
            ));
            fs::create_dir(&path)?;
            Ok(Self(path))
        }
    }
    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn pause_clears_input_and_rejects_held_keys_until_fresh_press() {
        let mut app = new_app(Game::new(87), None, true);
        let press = ElementState::Pressed;
        app.focus(true);
        assert!(!app.can_tick());
        app.key(KeyCode::KeyW, press, false);
        assert!(app.keys.is_empty());

        app.key(KeyCode::Enter, press, false);
        assert!(app.can_tick());
        app.key(KeyCode::KeyW, press, false);
        app.key(KeyCode::Space, press, false);
        assert!(app.keys.contains(&KeyCode::KeyW) && app.jump);
        app.dirty = false;

        app.key(KeyCode::Escape, press, false);
        assert!(!app.can_tick() && app.dirty);
        assert!(app.keys.is_empty() && !app.jump);
        app.key(KeyCode::Enter, press, true);
        assert!(!app.can_tick());
        app.key(KeyCode::Enter, press, false);
        app.key(KeyCode::KeyW, press, true);
        assert!(!app.keys.contains(&KeyCode::KeyW));
        app.key(KeyCode::KeyW, press, false);
        assert!(app.keys.contains(&KeyCode::KeyW));
        app.key(KeyCode::KeyW, ElementState::Released, false);
        assert!(app.keys.is_empty());
    }

    #[test]
    fn mouse_sensitivity_cycles_only_while_paused_and_applies_fractional_motion() -> io::Result<()>
    {
        let dir = TestFolder::new()?;
        let pref = dir.0.join("mouse-sensitivity");
        let mut app = new_app(Game::new(87), None, true);
        app.sensitivity_path = Some(pref.clone());
        app.focused = true;
        let press = ElementState::Pressed;
        let before = app.game.save();
        app.key(KeyCode::F6, press, true);
        assert_eq!(app.mouse_speed, MouseSpeed::Normal);
        app.key(KeyCode::F6, press, false);
        assert_eq!(app.mouse_speed, MouseSpeed::Fast);
        assert_eq!(MouseSpeed::load(&pref), MouseSpeed::Fast);
        assert_eq!(app.game.save(), before);
        app.resume();
        app.captured = true;
        app.key(KeyCode::F6, press, false);
        assert_eq!(app.mouse_speed, MouseSpeed::Fast);
        app.mouse_motion(8.0, 0.0);
        let mut expected = Game::load(&before).unwrap();
        expected.look(16, 0);
        assert_eq!(app.game.save(), expected.save());

        app.pause();
        app.key(KeyCode::F6, press, false);
        assert_eq!(app.mouse_speed, MouseSpeed::Slow);
        app.mouse_motion(32.0, 0.0);
        assert_eq!(app.game.save(), expected.save());
        app.resume();
        app.captured = true;
        app.mouse_motion(1.0, -1.0);
        assert_eq!(app.game.save(), expected.save());
        app.mouse_motion(1.0, -1.0);
        expected.look(1, -1);
        assert_eq!(app.game.save(), expected.save());
        app.mouse_motion(1.0, 0.0);
        app.pause();
        app.resume();
        app.captured = true;
        app.mouse_motion(1.0, 0.0);
        assert_eq!(app.game.save(), expected.save());

        app.pause();
        app.key(KeyCode::F6, press, false);
        assert_eq!(MouseSpeed::load(&pref), MouseSpeed::Normal);
        fs::write(&pref, b"bad value")?;
        assert_eq!(MouseSpeed::load(&pref), MouseSpeed::Normal);
        app.sensitivity_path = Some(dir.0.join("mouse-sensitivity/blocked"));
        app.key(KeyCode::F6, press, false);
        assert_eq!(app.mouse_speed, MouseSpeed::Fast);
        assert_eq!(app.game.save(), expected.save());
        Ok(())
    }

    #[test]
    fn keyboard_aim_and_edits_respect_pause_release_repeat_and_modifiers() {
        let mut game = Game::new(87);
        game.look(0, 275);
        let mut app = new_app(game, None, true);
        let original = app.game.save();
        let revision = app.game.revision();
        let press = ElementState::Pressed;
        app.focus(true);
        app.key(KeyCode::KeyF, press, false);
        assert_eq!(app.game.save(), original);
        app.resume();
        app.modifiers = ModifiersState::CONTROL;
        app.key(KeyCode::KeyJ, press, false);
        app.key(KeyCode::KeyF, press, false);
        app.keyboard_look();
        assert_eq!(app.game.save(), original);
        app.modifiers = ModifiersState::empty();
        app.key(KeyCode::KeyF, press, true);
        assert_eq!(app.game.save(), original);
        app.key(KeyCode::KeyF, press, false);
        assert_eq!(app.game.revision(), revision + 1);

        app.key(KeyCode::KeyI, press, false);
        app.key(KeyCode::KeyK, press, false);
        let before = app.game.camera();
        app.keyboard_look();
        assert_eq!(app.game.camera(), before, "opposing aim keys cancel");
        app.key(KeyCode::KeyK, ElementState::Released, false);
        app.keyboard_look();
        let aimed = app.game.camera();
        assert_ne!(aimed, before);
        app.focus(false);
        app.focus(true);
        app.resume();
        app.key(KeyCode::KeyI, press, true);
        app.keyboard_look();
        assert_eq!(app.game.camera(), aimed);
        app.key(KeyCode::KeyL, press, false);
        app.keyboard_look();
        assert_ne!(app.game.camera(), aimed);
    }

    #[test]
    fn focus_or_occlusion_requires_explicit_resume() {
        let mut app = new_app(Game::new(87), None, true);
        app.resume();
        assert!(app.paused);
        app.focus(true);
        app.resume();
        assert!(app.can_tick());

        app.focus(false);
        assert!(app.paused);
        app.focus(true);
        assert!(!app.can_tick());
        app.resume();
        app.occlude(true);
        app.resume();
        assert!(!app.can_tick());
        app.occlude(false);
        assert!(!app.can_tick() && app.dirty);
        app.resume();
        assert!(app.can_tick());
    }

    #[test]
    fn controller_menu_resumes_without_grabbing_mouse() {
        let mut app = new_app(Game::new(87), None, true);
        let now = Instant::now();
        app.controller_menu(now);
        assert!(app.paused);
        app.focus(true);
        app.controller_menu(now);
        assert!(app.can_tick());
        assert_eq!(app.next, now);
        assert!(!app.captured);
        app.key(KeyCode::KeyW, ElementState::Pressed, false);
        app.controller_menu(now);
        assert!(app.paused && app.keys.is_empty());
    }

    #[test]
    fn resize_smoke_requires_matching_surface_sizes_in_order() {
        let mut smoke = ResizeSmoke::default();
        let [small, large] = RESIZE_SMOKE_SIZES;
        smoke.frame(large, large);
        assert!(smoke.ready && !smoke.done());
        smoke.frame(large, large);
        smoke.frame(small, large);
        assert_eq!(smoke.rendered, 0);
        smoke.frame(small, small);
        smoke.frame(small, small);
        assert!(!smoke.done());
        smoke.frame(large, large);
        assert!(smoke.done());
    }

    #[cfg(all(target_os = "linux", feature = "input-timing"))]
    #[test]
    fn hardware_input_timing_requires_both_diagnostic_modes() {
        let launch = Launch::parse([OsString::from("--hardware-gl-input-timing")]).unwrap();
        assert!(launch.smoke && launch.hardware_gl_smoke && launch.input_timing);
        let software = Launch::parse([OsString::from("--input-timing")]).unwrap();
        assert!(software.smoke && software.input_timing && !software.hardware_gl_smoke);
        for first in ["--smoke", "--smoke-hardware-gl", "--input-timing"] {
            let conflicting = [first, "--hardware-gl-input-timing"].map(OsString::from);
            assert!(Launch::parse(conflicting).is_err());
        }
    }

    #[test]
    fn preview_argument_is_explicit_and_keeps_os_paths() {
        let flags = ["--preview-backup", "island backup.ocr", "--smoke"].map(OsString::from);
        let launch = Launch::parse(flags).unwrap();
        assert_eq!(launch.backup, Some(PathBuf::from("island backup.ocr")));
        assert!(launch.smoke && !launch.resize_smoke);
        for invalid in [
            vec!["--preview-backup"],
            vec!["--preview-backup", "--smoke"],
            vec!["--smoke", "--smoke-resize"],
            vec!["island.ocr"],
        ] {
            assert!(Launch::parse(invalid.into_iter().map(OsString::from)).is_err());
        }
    }

    #[test]
    fn valid_preview_has_no_writable_path_and_invalid_preview_does_not_fallback() -> io::Result<()>
    {
        let folder = TestFolder::new()?;
        let archive = folder.0.join("browser island.ocr");
        let original = Game::new(87).save();
        fs::write(&archive, &original)?;
        let launch = Launch {
            backup: Some(archive.clone()),
            ..Launch::default()
        };
        let (world, path) = launch.open_world()?;
        assert_eq!(world.save(), original);
        assert!(path.is_none());
        assert_eq!(fs::read(&archive)?, original);
        fs::write(&archive, b"bad backup")?;
        assert_eq!(
            launch.open_world().err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(fs::read(archive)?, b"bad backup");
        Ok(())
    }

    #[test]
    fn restore_argument_cannot_be_combined_with_preview_or_diagnostics() {
        let flags = ["--restore-backup", "from browser.ocr"].map(OsString::from);
        let launch = Launch::parse(flags).unwrap();
        assert_eq!(launch.restore, Some(PathBuf::from("from browser.ocr")));
        for invalid in [
            vec!["--restore-backup"],
            vec!["--restore-backup", "--smoke"],
            vec!["--restore-backup", "island.ocr", "--smoke"],
            vec!["--smoke", "--restore-backup", "island.ocr"],
            vec!["--preview-backup", "a.ocr", "--restore-backup", "b.ocr"],
            vec!["--restore-backup", "a.ocr", "--preview-backup", "b.ocr"],
        ] {
            assert!(Launch::parse(invalid.into_iter().map(OsString::from)).is_err());
        }
    }

    #[test]
    fn restore_preserves_backup_and_refuses_to_replace_any_existing_save() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let archive = folder.0.join("browser.ocr");
        let destination = folder.0.join("local").join("island.save");
        let original = Game::new(87).save();
        fs::write(&archive, &original)?;
        restore_backup(&archive, &destination)?;
        assert_eq!(fs::read(&destination)?, original);
        assert_eq!(fs::read(&archive)?, original);
        assert_eq!(startup_game(Some(destination.clone())).0.save(), original);

        let second = Game::new(88).save();
        fs::write(&archive, &second)?;
        assert_eq!(
            restore_backup(&archive, &destination).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&destination)?, original);
        assert_eq!(fs::read(&archive)?, second);
        assert_eq!(fs::read_dir(destination.parent().unwrap())?.count(), 1);
        Ok(())
    }

    #[test]
    fn invalid_or_oversized_restore_does_not_create_a_save_or_its_directory() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let archive = folder.0.join("browser.ocr");
        let destination = folder.0.join("local").join("island.save");
        fs::write(&archive, b"truncated")?;
        assert_eq!(
            restore_backup(&archive, &destination).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let mut oversized = fs::File::create(&archive)?;
        oversized.write_all(&Game::new(87).save())?;
        oversized.set_len(MAX_SAVE + 1)?;
        drop(oversized);
        assert_eq!(
            restore_backup(&archive, &destination).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert!(!destination.parent().unwrap().exists());
        Ok(())
    }

    #[test]
    fn backup_commands_reject_directories_and_preserve_blocking_files() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let source_dir = folder.0.join("not an archive.ocr");
        fs::create_dir(&source_dir)?;
        let blocked_parent = folder.0.join("not a folder");
        let output = blocked_parent.join("island.save");
        for action in [restore_backup, export_backup] {
            assert_eq!(
                action(&source_dir, &output).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
        assert!(!blocked_parent.exists());

        let valid = folder.0.join("valid.ocr");
        let bytes = Game::new(87).save();
        fs::write(&valid, &bytes)?;
        fs::write(&blocked_parent, b"keep this file")?;
        for action in [restore_backup, export_backup] {
            assert!(action(&valid, &output).is_err());
            assert!(!output.exists());
        }
        assert_eq!(fs::read(&blocked_parent)?, b"keep this file");
        assert_eq!(fs::read(&valid)?, bytes);
        assert_eq!(fs::read_dir(&folder.0)?.count(), 3);
        Ok(())
    }

    #[test]
    fn export_is_a_standalone_command() {
        let flags = ["--export-backup", "my island.ocr"].map(OsString::from);
        let launch = Launch::parse(flags).unwrap();
        assert_eq!(launch.export, Some(PathBuf::from("my island.ocr")));
        for invalid in [
            vec!["--export-backup"],
            vec!["--export-backup", ""],
            vec!["--export-backup", "a.ocr", "--preview-backup", "b.ocr"],
            vec!["--restore-backup", "a.ocr", "--export-backup", "b.ocr"],
            vec!["--smoke", "--export-backup", "a.ocr"],
            vec!["--export-backup", "a.ocr", "--smoke-resize"],
        ] {
            assert!(Launch::parse(invalid.into_iter().map(OsString::from)).is_err());
        }
    }

    #[test]
    fn f7_exports_unsaved_edits_only_from_the_focused_pause_panel() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let save = folder.0.join("island.save");
        let backups = folder.0.join("backups");
        let mut game = Game::new(20261219);
        game.look(0, 60);
        let saved = game.save();
        fs::write(&save, &saved)?;
        assert!(game.edit(Edit::Break));
        let edited = game.save();
        let mut app = new_app(game, Some(save.clone()), true);
        let press = ElementState::Pressed;

        app.key(KeyCode::F7, press, false); // No focus.
        app.focus(true);
        app.key(KeyCode::F7, press, true); // Held key.
        app.modifiers = ModifiersState::CONTROL;
        app.key(KeyCode::F7, press, false);
        app.modifiers = ModifiersState::empty();
        app.resume();
        app.key(KeyCode::F7, press, false);
        assert!(!backups.exists());

        app.pause();
        app.key(KeyCode::F7, press, false);
        assert_eq!(app.backup_status, BackupStatus::Saved);
        let files = fs::read_dir(&backups)?.collect::<io::Result<Vec<_>>>()?;
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path().extension().unwrap(), "ocr");
        assert_eq!(fs::read(files[0].path())?, edited);
        assert_eq!(fs::read(&save)?, saved);
        assert_eq!(app.game.save(), edited);

        // An unavailable destination reports failure instead of touching the save.
        app.path = Some(save.join("island.save"));
        app.key(KeyCode::F7, press, false);
        assert_eq!(app.backup_status, BackupStatus::Failed);
        assert_eq!(fs::read(&save)?, saved);
        app.resume();
        assert_eq!(app.backup_status, BackupStatus::Ready);

        // Read-only previews and smoke runs have no save path.
        app.pause();
        app.path = None;
        app.key(KeyCode::F7, press, false);
        assert_eq!(app.backup_status, BackupStatus::Ready);
        assert_eq!(fs::read_dir(backups)?.count(), 1);
        Ok(())
    }

    #[test]
    fn export_copies_saved_world_without_replacing_existing_files() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let save = folder.0.join("island.save");
        let destination = folder.0.join("island.ocr");
        let mut game = Game::new(79);
        game.look(77, 21);
        let original = game.save();
        fs::write(&save, &original)?;
        export_backup(&save, &destination)?;
        assert_eq!(fs::read(&destination)?, original);
        let edited = Game::new(10).save();
        fs::write(&save, &edited)?;
        assert_eq!(
            export_backup(&save, &destination).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            export_backup(&save, &save).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&destination)?, original);
        assert_eq!(fs::read(&save)?, edited);
        assert_eq!(fs::read_dir(&folder.0)?.count(), 2);
        Ok(())
    }

    #[test]
    fn export_rejects_missing_and_invalid_saves_without_creating_a_backup() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let save = folder.0.join("island.save");
        let destination = folder.0.join("exports").join("island.ocr");
        assert_eq!(
            export_backup(&save, &destination).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        fs::write(&save, b"truncated")?;
        assert_eq!(
            export_backup(&save, &destination).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert!(!destination.parent().unwrap().exists());
        assert_eq!(fs::read(&save)?, b"truncated");
        Ok(())
    }

    #[test]
    fn replacement_round_trips() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let path = folder.0.join("island.save");
        atomic_write(&path, &Game::new(23).save())?;
        let bytes = Game::new(24).save();
        atomic_write(&path, &bytes)?;
        let (loaded, writable_path) = startup_game(Some(path.clone()));
        assert_eq!(loaded.save(), bytes);
        assert_eq!(writable_path, Some(path));
        assert_eq!(fs::read_dir(&folder.0)?.count(), 1);
        Ok(())
    }

    #[test]
    fn missing_save_starts_fresh_and_allows_first_save() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let path = folder.0.join("missing").join("island.save");
        let (fresh, writable_path) = startup_game(Some(path.clone()));
        assert_eq!(fresh.save(), Game::new(20261219).save());
        assert_eq!(writable_path.as_deref(), Some(path.as_path()));
        assert!(!path.exists());
        atomic_write(&path, &fresh.save())?;
        assert_eq!(fs::read(&path)?, fresh.save());
        Ok(())
    }

    #[test]
    fn invalid_save_starts_fresh_without_enabling_overwrite() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let path = folder.0.join("island.save");
        let bytes = b"present but not an island save";
        fs::write(&path, bytes)?;
        let (fresh, writable_path) = startup_game(Some(path.clone()));
        assert_eq!(fresh.save(), Game::new(20261219).save());
        assert!(writable_path.is_none());
        assert_eq!(fs::read(&path)?, bytes);
        Ok(())
    }

    #[test]
    fn oversized_save_is_rejected_even_with_a_valid_prefix() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let path = folder.0.join("island.save");
        let mut oversized = fs::File::create(&path)?;
        oversized.write_all(&Game::new(23).save())?;
        oversized.set_len(MAX_SAVE + 1)?;
        drop(oversized);
        let (_, writable_path) = startup_game(Some(path.clone()));
        assert!(writable_path.is_none());
        assert_eq!(fs::metadata(&path)?.len(), MAX_SAVE + 1);
        Ok(())
    }

    #[test]
    fn failed_replacement_preserves_target_and_leaves_no_temporary_file() -> io::Result<()> {
        let folder = TestFolder::new()?;
        let path = folder.0.join("island.save");
        fs::create_dir(&path)?;
        let existing = path.join("existing");
        fs::write(&existing, b"keep me")?;
        assert!(atomic_write(&path, b"not written").is_err());
        assert_eq!(fs::read(&existing)?, b"keep me");
        assert_eq!(fs::read_dir(&folder.0)?.count(), 1);
        Ok(())
    }

    #[test]
    fn no_save_path_uses_default_world_with_saving_disabled() {
        let (fresh, writable_path) = startup_game(None);
        assert_eq!(fresh.save(), Game::new(20261219).save());
        assert!(writable_path.is_none());
    }
}
