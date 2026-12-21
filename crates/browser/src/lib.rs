//! Minimal single-threaded ABI. Returned pointers last until the corresponding buffer changes.
use island_core::{Block, Edit, Game, SAVE_BYTES};
use std::cell::RefCell;

struct Host {
    game: Game,
    mesh: Vec<f32>,
    save: Vec<u8>,
    incoming: Vec<u8>,
    camera: [f32; 6],
    revision: u32,
    dirty: bool,
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::new(Host {
        game: Game::new(87),
        mesh: Vec::new(),
        save: Vec::new(),
        incoming: vec![0; SAVE_BYTES],
        camera: [0.; 6],
        revision: 1,
        dirty: true,
    });
}

fn with<T>(f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with(|h| f(&mut h.borrow_mut()))
}

impl Host {
    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.dirty = true;
    }

    fn incoming_game(&self, len: usize) -> Option<Game> {
        self.incoming.get(..len).and_then(Game::load)
    }

    fn ensure_mesh(&mut self) {
        if self.dirty {
            self.game.mesh(&mut self.mesh);
            self.dirty = false;
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn game_reset(seed: u32) {
    with(|h| {
        h.game = Game::new(seed);
        h.changed();
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn game_tick(move_x: i32, move_z: i32, jump: i32) {
    with(|h| h.game.tick(move_x, move_z, jump != 0));
}
#[unsafe(no_mangle)]
pub extern "C" fn game_look(dx: i32, dy: i32) {
    with(|h| h.game.look(dx, dy));
}
#[unsafe(no_mangle)]
pub extern "C" fn game_edit(action: i32, block: i32) -> i32 {
    let e = match (action, block) {
        (0, _) => Edit::Break,
        (1, 1) => Edit::Place(Block::Ochre),
        (1, 2) => Edit::Place(Block::Clay),
        (1, 3) => Edit::Place(Block::Chalk),
        (1, 4) => Edit::Place(Block::Timber),
        (1, 5) => Edit::Place(Block::Teal),
        _ => return 0,
    };
    with(|h| {
        if h.game.edit(e) {
            h.changed();
            1
        } else {
            0
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn game_has_break_target() -> i32 {
    with(|h| i32::from(h.game.has_break_target()))
}
#[unsafe(no_mangle)]
pub extern "C" fn mesh_ptr() -> *const f32 {
    with(|h| {
        h.ensure_mesh();
        h.mesh.as_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn mesh_len() -> usize {
    with(|h| {
        h.ensure_mesh();
        h.mesh.len()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn mesh_revision() -> u32 {
    with(|h| h.revision)
}
#[unsafe(no_mangle)]
pub extern "C" fn camera_ptr() -> *const f32 {
    with(|h| {
        h.camera = h.game.camera();
        h.camera.as_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn save_ptr() -> *const u8 {
    with(|h| {
        h.save = h.game.save();
        h.save.as_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn save_len() -> usize {
    with(|h| h.save.len())
}
#[unsafe(no_mangle)]
pub extern "C" fn load_ptr() -> *mut u8 {
    with(|h| h.incoming.as_mut_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn load_cap() -> usize {
    SAVE_BYTES
}
#[unsafe(no_mangle)]
pub extern "C" fn check_save(len: usize) -> i32 {
    with(|h| i32::from(h.incoming_game(len).is_some()))
}

#[unsafe(no_mangle)]
pub extern "C" fn load_save(len: usize) -> i32 {
    with(|h| {
        let Some(game) = h.incoming_game(len) else {
            return 0;
        };
        h.game = game;
        h.changed();
        1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_bytes() -> Vec<u8> {
        assert!(!save_ptr().is_null());
        assert_eq!(save_len(), SAVE_BYTES);
        with(|h| h.save.clone())
    }

    fn mesh_vertices() -> Vec<f32> {
        assert!(mesh_len() > 0);
        with(|h| h.mesh.clone())
    }

    #[test]
    fn all_five_palette_ids_place_the_named_material_and_invalidate_the_mesh() {
        for (id, material) in [
            (1, Block::Ochre),
            (2, Block::Clay),
            (3, Block::Chalk),
            (4, Block::Timber),
            (5, Block::Teal),
        ] {
            game_reset(87);
            game_look(0, 500);
            let mut expected = Game::new(87);
            expected.look(0, 500);
            assert!(expected.edit(Edit::Break));
            assert_eq!(game_edit(0, 0), 1);
            assert_eq!(snapshot_bytes(), expected.save());

            let before_mesh = mesh_vertices();
            let revision = mesh_revision();
            assert!(expected.edit(Edit::Place(material)));
            assert_eq!(game_edit(1, id), 1, "palette ID {id}");
            assert_eq!(snapshot_bytes(), expected.save(), "palette ID {id}");
            assert_eq!(mesh_revision(), revision.wrapping_add(1));
            let mut vertices = vec![];
            expected.mesh(&mut vertices);
            assert_ne!(before_mesh, vertices);
            assert_eq!(mesh_vertices(), vertices, "palette ID {id}");
        }
    }

    #[test]
    fn rejected_changes_keep_the_snapshot_and_mesh_until_a_valid_restore() {
        game_reset(87);
        game_look(0, -500); // Clear sky, not a target.
        let before = snapshot_bytes();
        let before_mesh = mesh_vertices();
        let revision = mesh_revision();
        assert_eq!(game_edit(0, 0), 0);
        assert_eq!(game_edit(1, 1), 0);
        assert_eq!(game_edit(1, 7), 0);

        let other = Game::new(9);
        let other_save = other.save();
        with(|h| {
            h.incoming.copy_from_slice(&other_save);
            h.incoming[0] = 0;
        });
        assert_eq!(load_save(SAVE_BYTES), 0);
        with(|h| h.incoming.copy_from_slice(&other_save));
        assert_eq!(load_save(SAVE_BYTES - 1), 0);
        assert_eq!(load_save(SAVE_BYTES + 1), 0);
        assert_eq!(snapshot_bytes(), before);
        assert_eq!(mesh_revision(), revision);
        assert_eq!(mesh_vertices(), before_mesh);

        assert_ne!(other_save, before);
        assert_eq!(load_save(SAVE_BYTES), 1);
        assert_eq!(snapshot_bytes(), other_save);
        assert_eq!(mesh_revision(), revision.wrapping_add(1));
        let mut vertices = vec![];
        other.mesh(&mut vertices);
        assert_ne!(vertices, before_mesh);
        assert_eq!(mesh_vertices(), vertices);
    }

    #[test]
    fn checking_a_candidate_does_not_replace_the_world() {
        game_reset(87);
        let before = with(|h| h.game.save());
        let revision = mesh_revision();
        let other = Game::new(9).save();
        with(|h| h.incoming.copy_from_slice(&other));
        assert_eq!(check_save(SAVE_BYTES), 1);
        assert_eq!(check_save(SAVE_BYTES + 1), 0);
        with(|h| h.incoming[0] = 0);
        assert_eq!(check_save(SAVE_BYTES), 0);
        assert_eq!(mesh_revision(), revision);
        assert_eq!(with(|h| h.game.save()), before);
    }

    #[test]
    fn snapshot_and_mesh_lifecycle() {
        game_reset(87);
        let before = mesh_revision();
        assert!(!mesh_ptr().is_null());
        assert!(mesh_len() > 0);
        assert!(!camera_ptr().is_null());
        game_tick(0, 0, 0);
        assert_eq!(before, mesh_revision());
        game_look(0, -500);
        assert_eq!(game_has_break_target(), 0);
        game_look(0, 1000);
        assert_eq!(game_has_break_target(), 1);
        assert_eq!(mesh_revision(), before);
        assert_eq!(game_edit(1, 7), 0);
        assert_eq!(game_edit(0, 0), 1);
        assert_ne!(before, mesh_revision());
        assert!(!save_ptr().is_null());
        let len = save_len();
        assert_eq!(len, load_cap());
        assert!(!load_ptr().is_null());
        with(|h| h.incoming.copy_from_slice(&h.save));
        assert_eq!(load_save(len - 1), 0);
        assert_eq!(load_save(len), 1);
    }
}
