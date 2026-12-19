#[cfg(any(feature = "gamepad", test))]
mod gamepad;
mod gpu;

use gpu::Gpu;
use island_core::{Block, Edit, Game};
use std::{
    collections::HashSet,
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
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

const STEP: Duration = Duration::from_nanos(16_666_667);
const BLOCKS: [Block; 5] = [
    Block::Ochre,
    Block::Clay,
    Block::Chalk,
    Block::Timber,
    Block::Teal,
];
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
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing save folder"))?;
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
    let result = prepared.and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

struct App {
    game: Game,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    path: Option<PathBuf>,
    keys: HashSet<KeyCode>,
    selected: usize,
    captured: bool,
    focused: bool,
    occluded: bool,
    dirty: bool,
    next: Instant,
    jump: bool,
    #[cfg(feature = "gamepad")]
    controller: Option<gamepad::Controller>,
    smoke: bool,
    frames: u32,
    smoke_deadline: Instant,
    error: Option<String>,
}
impl App {
    fn release(&mut self) {
        self.captured = false;
        self.keys.clear();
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
    fn persist(&self) {
        if let Some(p) = &self.path
            && let Err(e) = atomic_write(p, &self.game.save())
        {
            eprintln!("Could not save island: {e}");
        }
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
            .with_title("Ochre Reach | WASD · Space · 1–5 · Click to look · F5 Save")
            .with_inner_size(winit::dpi::LogicalSize::new(1000.0, 680.0));
        let w = match e.create_window(attr) {
            Ok(w) => Arc::new(w),
            Err(err) => return self.stop(e, err.to_string()),
        };
        match pollster::block_on(Gpu::new(w.clone(), e.owned_display_handle())) {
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
                if !self.smoke {
                    self.persist();
                }
                e.exit();
            }
            WindowEvent::Focused(active) => {
                self.focused = active;
                if !active {
                    self.release();
                }
                self.next = Instant::now();
            }
            WindowEvent::Occluded(active) => {
                self.occluded = active;
                if active {
                    self.release();
                } else {
                    self.dirty = true;
                }
                self.next = Instant::now();
            }
            WindowEvent::Resized(p) => {
                if let Some(g) = &mut self.gpu {
                    g.resize(p.width, p.height);
                }
                self.dirty = true;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return;
                };
                if event.state == ElementState::Released {
                    self.keys.remove(&key);
                    return;
                }
                self.keys.insert(key);
                if event.repeat {
                    return;
                }
                match key {
                    KeyCode::Escape => self.release(),
                    KeyCode::F5 => self.persist(),
                    KeyCode::Space => self.jump = true,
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
                    _ => {}
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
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
                if let Some(g) = &mut self.gpu {
                    match g.draw(&w, &self.game, self.selected) {
                        Ok(true) => {
                            self.frames += 1;
                            if self.smoke {
                                println!("desktop smoke: presented one frame");
                                e.exit();
                            }
                        }
                        Ok(false) => self.dirty = true,
                        Err(err) => self.stop(e, err.to_string()),
                    }
                }
            }
            _ => {}
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, ev: DeviceEvent) {
        if self.captured
            && self.focused
            && let DeviceEvent::MouseMotion { delta: (x, y) } = ev
        {
            self.game.look(x.round() as i32, y.round() as i32);
            self.dirty |= x != 0.0 || y != 0.0;
        }
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        let now = Instant::now();
        if self.smoke && now >= self.smoke_deadline {
            self.stop(e, "No graphics frame presented before smoke timeout");
            return;
        }
        if (self.focused && !self.occluded) || self.smoke {
            if now.saturating_duration_since(self.next) > STEP * 5 {
                self.next = now;
            }
            let pressed = |a, b| i32::from(self.keys.contains(&a) || self.keys.contains(&b));
            while now >= self.next {
                let before = self.game.camera();
                #[cfg(feature = "gamepad")]
                let pad = self
                    .controller
                    .as_mut()
                    .map_or_else(gamepad::Input::default, gamepad::Controller::poll);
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
                self.dirty |= before != self.game.camera();
                self.next += STEP;
            }
            e.set_control_flow(ControlFlow::WaitUntil(self.next));
        } else {
            e.set_control_flow(ControlFlow::Wait);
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
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let (game, path) = startup_game(if smoke { None } else { save_path() });
    let now = Instant::now();
    let mut app = App {
        game,
        path,
        window: None,
        gpu: None,
        keys: HashSet::new(),
        selected: 0,
        captured: false,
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
        frames: 0,
        smoke_deadline: now + Duration::from_secs(10),
        error: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(e) = app.error {
        return Err(e.into());
    }
    if smoke && app.frames == 0 {
        return Err("Desktop smoke exited without drawing".into());
    }
    Ok(())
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
