//! C ABI for thin platform clients. All game logic remains in island-core.
use island_core::{Block, Edit, Game, SAVE_BYTES};
use std::{ptr, slice};

pub struct OchreGame {
    game: Game,
    mesh: Vec<f32>,
    mesh_stale: bool,
}

impl OchreGame {
    fn boxed(game: Game) -> *mut Self {
        Box::into_raw(Box::new(Self {
            game,
            mesh: Vec::new(),
            mesh_stale: true,
        }))
    }
}

#[repr(C)]
#[derive(Default)]
pub struct OchreCamera {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub direction_x: f32,
    pub direction_y: f32,
    pub direction_z: f32,
}

#[repr(C)]
pub struct OchreMesh {
    pub data: *const f32,
    pub len: usize,
}

#[unsafe(no_mangle)]
pub extern "C" fn ochre_game_create(seed: u32) -> *mut OchreGame {
    OchreGame::boxed(Game::new(seed))
}

/// # Safety
/// At the expected length, a non-null pointer must allow reading that many bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ochre_game_load(bytes: *const u8, len: usize) -> *mut OchreGame {
    if bytes.is_null() || len != SAVE_BYTES {
        return ptr::null_mut();
    }
    Game::load(unsafe { slice::from_raw_parts(bytes, len) })
        .map_or(ptr::null_mut(), OchreGame::boxed)
}

/// # Safety
/// A non-null handle must be live, uniquely owned, and not used after this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ochre_game_destroy(game: *mut OchreGame) {
    if !game.is_null() {
        drop(unsafe { Box::from_raw(game) });
    }
}

/// # Safety
/// A non-null handle must be live and exclusively accessible during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ochre_game_tick(
    game: *mut OchreGame,
    lateral: i32,
    forward: i32,
    jump: bool,
) {
    if let Some(state) = unsafe { game.as_mut() } {
        state.game.tick(lateral, forward, jump);
    }
}

/// # Safety
/// A non-null handle must be live and exclusively accessible during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ochre_game_look(game: *mut OchreGame, dx: i32, dy: i32) {
    if let Some(state) = unsafe { game.as_mut() } {
        state.game.look(dx, dy);
    }
}

/// # Safety
/// A non-null handle must be live and exclusively accessible during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ochre_game_edit(game: *mut OchreGame, value: u8) -> bool {
    let edit = match value {
        0 => Edit::Break,
        1 => Edit::Place(Block::Ochre),
        2 => Edit::Place(Block::Clay),
        3 => Edit::Place(Block::Chalk),
        4 => Edit::Place(Block::Timber),
        5 => Edit::Place(Block::Teal),
        _ => return false,
    };
    let Some(state) = (unsafe { game.as_mut() }) else {
        return false;
    };
    let edited = state.game.edit(edit);
    state.mesh_stale |= edited;
    edited
}

/// # Safety
/// A non-null handle must be live and not concurrently mutated during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ochre_game_has_break_target(game: *const OchreGame) -> bool {
    unsafe { game.as_ref() }.is_some_and(|state| state.game.has_break_target())
}

/// # Safety
/// A non-null handle must be live and exclusively accessible during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ochre_game_camera(game: *mut OchreGame) -> OchreCamera {
    let Some(state) = (unsafe { game.as_ref() }) else {
        return OchreCamera::default();
    };
    let [x, y, z, direction_x, direction_y, direction_z] = state.game.camera();
    OchreCamera {
        x,
        y,
        z,
        direction_x,
        direction_y,
        direction_z,
    }
}

/// # Safety
/// A non-null handle must be live and exclusively accessible during the call.
/// Read the borrowed mesh only before the next call on this handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ochre_game_mesh(game: *mut OchreGame) -> OchreMesh {
    let Some(state) = (unsafe { game.as_mut() }) else {
        return OchreMesh {
            data: ptr::null(),
            len: 0,
        };
    };
    if state.mesh_stale {
        state.game.mesh(&mut state.mesh);
        state.mesh_stale = false;
    }
    OchreMesh {
        data: state.mesh.as_ptr(),
        len: state.mesh.len(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ochre_game_save_size() -> usize {
    SAVE_BYTES
}

/// # Safety
/// A non-null handle must be live and exclusively accessible during the call.
/// If capacity is sufficient and out is non-null, it must allow writing
/// SAVE_BYTES bytes and not alias the handle or any of its storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ochre_game_save(
    game: *mut OchreGame,
    out: *mut u8,
    capacity: usize,
) -> bool {
    if out.is_null() || capacity < SAVE_BYTES {
        return false;
    }
    let Some(state) = (unsafe { game.as_ref() }) else {
        return false;
    };
    let bytes = state.game.save();
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), out, SAVE_BYTES) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_round_trips_and_rejects_bad_buffers() {
        // Each pointer here is null, or has the allocation and lifetime required by the API.
        unsafe {
            let game = ochre_game_create(87);
            let mut snapshot = vec![0; ochre_game_save_size()];
            assert!(!ochre_game_save(
                game,
                snapshot.as_mut_ptr(),
                snapshot.len() - 1
            ));
            assert_eq!(snapshot[0], 0);
            assert!(!ochre_game_save(game, ptr::null_mut(), snapshot.len()));
            assert!(ochre_game_save(game, snapshot.as_mut_ptr(), snapshot.len()));
            assert_eq!(snapshot, Game::new(87).save());
            let restored = ochre_game_load(snapshot.as_ptr(), snapshot.len());
            assert!(!restored.is_null());
            assert!(ochre_game_load(snapshot.as_ptr(), snapshot.len() - 1).is_null());
            assert!(ochre_game_load(ptr::null(), snapshot.len()).is_null());
            snapshot[0] ^= 1;
            assert!(ochre_game_load(snapshot.as_ptr(), snapshot.len()).is_null());
            assert!(ochre_game_save(
                restored,
                snapshot.as_mut_ptr(),
                snapshot.len()
            ));
            assert_eq!(snapshot, Game::new(87).save());
            ochre_game_destroy(restored);
            ochre_game_destroy(game);
        }
    }

    #[test]
    fn controls_and_mesh_match_the_core() {
        unsafe {
            let handle = ochre_game_create(87);
            let mut direct = Game::new(87);
            let first = ochre_game_mesh(handle);
            assert!(first.len > 0);
            let reused = ochre_game_mesh(handle);
            assert_eq!(first.data, reused.data);
            assert_eq!(first.len, reused.len);
            ochre_game_tick(handle, 1, -1, true);
            direct.tick(1, -1, true);
            ochre_game_look(handle, 0, 400);
            direct.look(0, 400);
            assert!(ochre_game_has_break_target(handle));
            assert_eq!(ochre_game_mesh(handle).data, first.data);
            assert!(!ochre_game_edit(handle, 99));
            assert!(ochre_game_edit(handle, 0));
            assert!(direct.edit(Edit::Break));
            let c = ochre_game_camera(handle);
            assert_eq!(
                [c.x, c.y, c.z, c.direction_x, c.direction_y, c.direction_z],
                direct.camera()
            );
            let edited = ochre_game_mesh(handle);
            let mut expected = Vec::new();
            direct.mesh(&mut expected);
            assert_eq!(slice::from_raw_parts(edited.data, edited.len), expected);
            ochre_game_destroy(handle);
        }
    }

    #[test]
    fn every_palette_value_places_the_named_material_and_updates_the_mobile_mesh() {
        for (value, material) in [
            (1, Block::Ochre),
            (2, Block::Clay),
            (3, Block::Chalk),
            (4, Block::Timber),
            (5, Block::Teal),
        ] {
            // Each handle is owned by this iteration. Copy borrowed vertices
            // before the next bridge call can rebuild the buffer.
            unsafe {
                let handle = ochre_game_create(87);
                let mut direct = Game::new(87);
                let mut bytes = vec![0; ochre_game_save_size()];
                ochre_game_look(handle, 0, 500);
                direct.look(0, 500);
                assert!(ochre_game_edit(handle, 0));
                assert!(direct.edit(Edit::Break));
                let before = ochre_game_mesh(handle);
                let before = slice::from_raw_parts(before.data, before.len).to_vec();

                assert!(ochre_game_edit(handle, value), "palette value {value}");
                assert!(direct.edit(Edit::Place(material)));
                assert!(ochre_game_save(handle, bytes.as_mut_ptr(), bytes.len()));
                assert_eq!(bytes, direct.save(), "palette value {value}");
                let after = ochre_game_mesh(handle);
                let actual = slice::from_raw_parts(after.data, after.len);
                let mut expected = vec![];
                direct.mesh(&mut expected);
                assert_ne!(before, expected, "placement must change rendered geometry");
                assert_eq!(actual, expected, "palette value {value}");
                ochre_game_destroy(handle);
            }
        }
    }

    #[test]
    fn null_handles_are_safe_no_ops() {
        unsafe {
            let nil = ptr::null_mut();
            ochre_game_tick(nil, 0, 0, false);
            ochre_game_look(nil, 0, 0);
            assert!(!ochre_game_edit(nil, 0));
            assert!(!ochre_game_has_break_target(nil));
            assert_eq!(ochre_game_camera(nil).y, 0.0);
            assert!(ochre_game_mesh(nil).data.is_null());
            let mut out = vec![0; SAVE_BYTES];
            assert!(!ochre_game_save(nil, out.as_mut_ptr(), out.len()));
            ochre_game_destroy(nil);
        }
    }
}
