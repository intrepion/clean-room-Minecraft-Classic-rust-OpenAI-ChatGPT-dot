//! CPU-only benchmark of a real edit followed by a mesh rebuild.
use island_core::{Block, Edit, Game};
use std::hint::black_box;
use std::time::Instant;

const PAIRS: usize = 100;
const BROKEN_TRIANGLES: usize = 16_360;
const RESTORED_TRIANGLES: usize = 16_352;

fn fixture() -> Game {
    let mut game = Game::new(87);
    // Normalize the target to clay, then alternate break and restoration.
    game.look(0, 60);
    assert!(game.edit(Edit::Break));
    assert!(game.edit(Edit::Place(Block::Clay)));
    game
}

fn edit_and_mesh(game: &mut Game, mesh: &mut Vec<f32>, edit: Edit) {
    assert!(game.edit(edit), "benchmark edit must change the world");
    game.mesh(mesh);
    black_box(mesh.as_slice());
}

fn nearest_rank(sorted: &[u128], percent: usize) -> u128 {
    sorted[(sorted.len() * percent).div_ceil(100) - 1]
}

fn report(samples: &mut [u128]) -> String {
    samples.sort_unstable();
    format!(
        "{{\"p50\":{},\"p95\":{},\"p99\":{}}}",
        nearest_rank(samples, 50),
        nearest_rank(samples, 95),
        nearest_rank(samples, 99)
    )
}

fn main() {
    let mut game = fixture();
    let mut mesh = Vec::new();
    // Warm both scene variants and allocate enough mesh space before timing.
    edit_and_mesh(&mut game, &mut mesh, Edit::Break);
    assert_eq!(mesh.len() / 18, BROKEN_TRIANGLES);
    edit_and_mesh(&mut game, &mut mesh, Edit::Place(Block::Clay));
    assert_eq!(mesh.len() / 18, RESTORED_TRIANGLES);
    let capacity = mesh.capacity();

    let mut broken = [0; PAIRS];
    let mut restored = [0; PAIRS];
    for (broken, restored) in broken.iter_mut().zip(restored.iter_mut()) {
        let start = Instant::now();
        edit_and_mesh(&mut game, &mut mesh, Edit::Break);
        *broken = start.elapsed().as_nanos();
        assert_eq!(mesh.len() / 18, BROKEN_TRIANGLES);

        let start = Instant::now();
        edit_and_mesh(&mut game, &mut mesh, Edit::Place(Block::Clay));
        *restored = start.elapsed().as_nanos();
        assert_eq!(mesh.len() / 18, RESTORED_TRIANGLES);
    }
    assert_eq!(mesh.capacity(), capacity, "warmed mesh buffer grew");
    println!(
        concat!(
            "{{\"pairs\":{},\"broken_triangles\":{},\"restored_triangles\":{},",
            "\"break_and_mesh_ns\":{},\"place_and_mesh_ns\":{}}}"
        ),
        PAIRS,
        BROKEN_TRIANGLES,
        RESTORED_TRIANGLES,
        report(&mut broken),
        report(&mut restored)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternating_edits_rebuild_and_restore_the_scene() {
        let mut game = fixture();
        let mut mesh = Vec::new();
        game.mesh(&mut mesh);
        assert_eq!(mesh.len() / 18, RESTORED_TRIANGLES);
        let initial = mesh.clone();
        let revision = game.revision();
        edit_and_mesh(&mut game, &mut mesh, Edit::Break);
        assert_eq!(mesh.len() / 18, BROKEN_TRIANGLES);
        assert_ne!(mesh, initial);
        edit_and_mesh(&mut game, &mut mesh, Edit::Place(Block::Clay));
        assert_eq!(mesh, initial);
        assert_eq!(game.revision(), revision + 2);
        let capacity = mesh.capacity();
        edit_and_mesh(&mut game, &mut mesh, Edit::Break);
        edit_and_mesh(&mut game, &mut mesh, Edit::Place(Block::Clay));
        assert_eq!(mesh.capacity(), capacity);
    }

    #[test]
    fn percentiles_use_nearest_rank() {
        assert_eq!(nearest_rank(&[7], 99), 7);
        let samples: Vec<u128> = (1..=100).collect();
        for p in [50, 95, 99] {
            assert_eq!(nearest_rank(&samples, p), p as u128);
        }
    }
}
