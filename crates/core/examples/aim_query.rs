//! Batched CPU-only costs for the production read-only break-target query.
use island_core::{Block, Game};
use std::hint::black_box;
use std::time::Instant;

const BATCH: usize = 16_384;
const BATCHES: usize = 31;
const WARMUP: usize = 3;

fn fixture(depth: Option<usize>) -> Game {
    // Isolate ray length from terrain generation: look along +Z from a
    // fractional eye coordinate, with a single block or empty space.
    let mut bytes = Game::new(0).save();
    for (i, value) in [10 * 1024 + 512_i32, 1024, 10 * 1024 + 512, 0, 0, 0]
        .into_iter()
        .enumerate()
    {
        bytes[4 + 4 * i..8 + 4 * i].copy_from_slice(&value.to_le_bytes());
    }
    bytes[28..].fill(0);
    if let Some(z) = depth {
        bytes[28 + (2 * 48 + z) * 48 + 10] = Block::Ochre as u8;
    }
    Game::load(&bytes).expect("aim fixture must be a valid world")
}

fn queries(game: &Game, count: usize) -> usize {
    let mut hits = 0;
    for _ in 0..count {
        // Keep LTO from hoisting the constant fixture query out of the batch.
        hits += usize::from(black_box(black_box(game).has_break_target()));
    }
    hits
}

fn median_and_p95(samples: &mut [f64]) -> [f64; 2] {
    samples.sort_unstable_by(f64::total_cmp);
    [50, 95].map(|rank| samples[(samples.len() * rank).div_ceil(100) - 1])
}

fn main() {
    let cases = [
        ("near", Some(11), true),
        ("far", Some(16), true),
        ("miss", None, false),
    ];
    let worlds = cases.map(|(_, depth, _)| fixture(depth));
    let initial = worlds
        .each_ref()
        .map(|world| (world.save(), world.revision()));
    let mut averages = [[0.; BATCHES]; 3];
    for round in 0..BATCHES + WARMUP {
        // Rotate execution order so one case is not always first in a round.
        for offset in 0..cases.len() {
            let i = (round + offset) % cases.len();
            let started = Instant::now();
            let hits = queries(&worlds[i], BATCH);
            let elapsed = started.elapsed().as_nanos();
            assert_eq!(hits, if cases[i].2 { BATCH } else { 0 }, "{}", cases[i].0);
            if round >= WARMUP {
                averages[i][round - WARMUP] = elapsed as f64 / BATCH as f64;
            }
        }
    }
    for (i, (name, _, _)) in cases.into_iter().enumerate() {
        assert_eq!(worlds[i].save(), initial[i].0);
        assert_eq!(worlds[i].revision(), initial[i].1);
        let [median, p95] = median_and_p95(&mut averages[i]);
        println!(
            "{{\"case\":\"{name}\",\"queries_per_batch\":{BATCH},\"batches\":{BATCHES},\
             \"median_batch_mean_ns\":{median:.2},\"p95_batch_mean_ns\":{p95:.2}}}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_near_and_far_but_not_beyond_limit_without_mutation() {
        for (depth, expected) in [(Some(11), 4), (Some(16), 4), (Some(17), 0), (None, 0)] {
            let game = fixture(depth);
            let before = game.save();
            let revision = game.revision();
            assert_eq!(queries(&game, 4), expected);
            assert_eq!(game.save(), before);
            assert_eq!(game.revision(), revision);
        }
    }

    #[test]
    fn percentile_labels_match_batch_mean_order_statistics() {
        assert_eq!(median_and_p95(&mut [4., 1., 5., 2., 3.]), [3., 5.]);
    }
}
