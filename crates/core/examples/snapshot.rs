//! CPU-only costs of the save format shared by all clients.
use island_core::{Edit, Game};
use std::{hint::black_box, time::Instant};

const BATCH: usize = 1024;
const SAMPLES: usize = 31;
const WARMUP: usize = 3;

struct Fixtures {
    game: Game,
    valid: Vec<u8>,
    invalid_tail: Vec<u8>,
}

impl Fixtures {
    fn new() -> Self {
        let mut game = Game::new(20261219);
        game.look(0, 60);
        assert!(game.edit(Edit::Break));
        let valid = game.save();
        let mut invalid_tail = valid.clone();
        *invalid_tail.last_mut().expect("nonempty snapshot") = u8::MAX;
        assert_eq!(Game::load(&valid).unwrap().save(), valid);
        assert!(Game::load(&invalid_tail).is_none());
        Self {
            game,
            valid,
            invalid_tail,
        }
    }
}

#[derive(Clone, Copy)]
enum Case {
    Encode,
    Decode,
    Truncated,
    InvalidTail,
}

impl Case {
    const ALL: [Self; 4] = [
        Self::Encode,
        Self::Decode,
        Self::Truncated,
        Self::InvalidTail,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Encode => "encode",
            Self::Decode => "decode",
            Self::Truncated => "reject_truncated",
            Self::InvalidTail => "reject_invalid_tail",
        }
    }

    fn batch(self, fixture: &Fixtures, size: usize) -> usize {
        match self {
            Self::Encode => (0..size)
                .map(|_| black_box(black_box(&fixture.game).save()).len())
                .sum(),
            Self::Decode | Self::Truncated | Self::InvalidTail => {
                let bytes = match self {
                    Self::Decode => &fixture.valid[..],
                    Self::Truncated => &fixture.valid[..fixture.valid.len() - 1],
                    Self::InvalidTail => &fixture.invalid_tail[..],
                    Self::Encode => unreachable!(),
                };
                (0..size)
                    .map(|_| usize::from(black_box(Game::load(black_box(bytes))).is_some()))
                    .sum()
            }
        }
    }

    fn expected(self, byte_count: usize, size: usize) -> usize {
        match self {
            Self::Encode => byte_count * size,
            Self::Decode => size,
            Self::Truncated | Self::InvalidTail => 0,
        }
    }
}

fn percentiles(samples: &mut [f64]) -> [f64; 2] {
    samples.sort_unstable_by(f64::total_cmp);
    [50, 95].map(|rank| samples[(samples.len() * rank).div_ceil(100) - 1])
}

fn main() {
    let fixture = Fixtures::new();
    let snapshot_bytes = fixture.valid.len();
    let mut samples = [[0.; SAMPLES]; Case::ALL.len()];
    for round in 0..WARMUP + SAMPLES {
        // Rotate sampling order rather than always measuring encode first.
        for offset in 0..Case::ALL.len() {
            let i = (round + offset) % Case::ALL.len();
            let case = Case::ALL[i];
            let start = Instant::now();
            let actual = case.batch(&fixture, BATCH);
            let elapsed = start.elapsed();
            assert_eq!(
                actual,
                case.expected(snapshot_bytes, BATCH),
                "{}",
                case.name()
            );
            if round >= WARMUP {
                samples[i][round - WARMUP] = elapsed.as_nanos() as f64 / BATCH as f64;
            }
        }
    }
    assert_eq!(fixture.game.save(), fixture.valid);
    for (case, values) in Case::ALL.into_iter().zip(&mut samples) {
        let [median, p95] = percentiles(values);
        println!(
            "{{\"case\":\"{}\",\"snapshot_bytes\":{snapshot_bytes},             \"operations_per_batch\":{BATCH},\"batches\":{SAMPLES},             \"median_batch_mean_ns\":{median:.2},\"p95_batch_mean_ns\":{p95:.2}}}",
            case.name()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cases_accept_only_an_exact_valid_world() {
        let fixture = Fixtures::new();
        assert_eq!(fixture.valid.len(), 55_324);
        assert_eq!(Case::Encode.batch(&fixture, 3), fixture.valid.len() * 3);
        assert_eq!(Case::Decode.batch(&fixture, 3), 3);
        assert_eq!(Case::Truncated.batch(&fixture, 3), 0);
        assert_eq!(Case::InvalidTail.batch(&fixture, 3), 0);
    }

    #[test]
    fn uses_nearest_rank_on_batch_averages() {
        assert_eq!(percentiles(&mut [5.0, 2.0, 4.0, 1.0, 3.0]), [3.0, 5.0]);
    }
}
