//! Fixed 60 Hz world simulation. Positions are Q10; floating point is rendering only.
const S: i32 = 1024;
const W: i32 = 48;
const H: i32 = 24;
const CELLS: usize = (W * W * H) as usize;
const R: i32 = 280;
const BODY: i32 = 1740;
const EYE: i32 = 1580;
const MAGIC: &[u8; 4] = b"OCR1";
pub const SAVE_BYTES: usize = 4 + 6 * 4 + CELLS;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Block {
    Ochre = 1,
    Clay = 2,
    Chalk = 3,
    Timber = 4,
    Teal = 5,
}
pub enum Edit {
    Break,
    Place(Block),
}

#[derive(Clone)]
pub struct Game {
    voxels: Vec<u8>,
    p: [i32; 3],
    vy: i32,
    yaw: i32,
    pitch: i32,
    revision: u32,
}

fn index([x, y, z]: [i32; 3]) -> Option<usize> {
    if (0..W).contains(&x) && (0..H).contains(&y) && (0..W).contains(&z) {
        Some(((y * W + z) * W + x) as usize)
    } else {
        None
    }
}
fn cell(p: [i32; 3]) -> [i32; 3] {
    p.map(|v| v.div_euclid(S))
}
fn hash(x: i32, z: i32, seed: u32) -> u32 {
    let mut a =
        seed ^ (x as u32).wrapping_mul(1_663_339_861) ^ (z as u32).wrapping_mul(668_265_263);
    a = (a ^ (a >> 15)).wrapping_mul(2_246_822_519);
    a ^ (a >> 13)
}
fn sin(a: i32) -> i32 {
    // Integer parabolic approximation; angles wrap once every 4096 units.
    let t = a.rem_euclid(4096);
    let x = if t < 2048 { t } else { t - 2048 };
    let v = x * (2048 - x) / 1024;
    if t < 2048 { v } else { -v }
}
fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

impl Game {
    pub fn new(seed: u32) -> Self {
        let mut g = Self {
            voxels: vec![0; CELLS],
            p: [W / 2 * S + S / 2, 0, W / 2 * S + S / 2],
            vy: 0,
            yaw: 0,
            pitch: -95,
            revision: 1,
        };
        for z in 0..W {
            for x in 0..W {
                let a = x - W / 2;
                let b = z - W / 2;
                let drift = sin((z * 97 + (seed % 100) as i32) * 2) / 256;
                let ridge = sin(x * 69 + z * 41) / 330;
                let radial = (a + drift).pow(2) + b.pow(2);
                let top = (12 + ridge - radial / 48).clamp(0, H - 4);
                for y in 0..=top.max(3) {
                    let v = if y > top {
                        6
                    } else if y == top {
                        if top <= 4 { 3 } else { 1 }
                    } else if y % 4 == 0 {
                        3
                    } else {
                        2
                    };
                    g.voxels[index([x, y, z]).unwrap()] = v;
                }
                if radial > 50 && radial < 220 && top > 6 && hash(x, z, seed).is_multiple_of(63) {
                    for y in top + 1..=top + 2 {
                        g.voxels[index([x, y, z]).unwrap()] = 4;
                    }
                    g.voxels[index([x, top + 3, z]).unwrap()] = 5;
                }
                if a == 0 && b == 0 {
                    g.p[1] = (top + 1) * S;
                }
            }
        }
        g
    }

    fn voxel(&self, p: [i32; 3]) -> u8 {
        index(p).map_or(0, |i| self.voxels[i])
    }

    fn collides(&self, p: [i32; 3]) -> bool {
        let lo = cell(add(p, [-R, 0, -R]));
        let hi = cell(add(p, [R - 1, BODY - 1, R - 1]));
        if lo[0] < 0 || lo[1] < 0 || lo[2] < 0 || hi[0] >= W || hi[2] >= W || hi[1] > H + 8 {
            return true;
        }
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                for x in lo[0]..=hi[0] {
                    if matches!(self.voxel([x, y, z]), 1..=5) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn advance(&mut self, axis: usize, delta: i32) -> bool {
        let mut p = self.p;
        p[axis] += delta;
        if !self.collides(p) {
            self.p = p;
            return true;
        }
        // Find last legal fixed-point coordinate to avoid hovering at contact.
        let mut lo = 0;
        let mut hi = delta.abs();
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            p[axis] = self.p[axis] + mid * delta.signum();
            if self.collides(p) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        self.p[axis] += lo * delta.signum();
        false
    }

    pub fn tick(&mut self, lateral: i32, forward: i32, jump: bool) {
        let (side, ahead) = (lateral.signum(), forward.signum());
        let speed = if side != 0 && ahead != 0 { 55 } else { 77 };
        let (s, c) = (sin(self.yaw), sin(self.yaw + 1024));
        self.advance(0, (side * c + ahead * s) * speed / S);
        self.advance(2, (ahead * c - side * s) * speed / S);
        if jump && self.collides(add(self.p, [0, -1, 0])) {
            self.vy = 169;
        }
        self.vy = (self.vy - 9).max(-280);
        if !self.advance(1, self.vy) {
            self.vy = 0;
        }
    }

    pub fn look(&mut self, dx: i32, dy: i32) {
        self.yaw = (self.yaw + dx.clamp(-4096, 4096) * 2).rem_euclid(4096);
        self.pitch = (self.pitch - dy.clamp(-4096, 4096) * 2).clamp(-995, 995);
    }

    fn direction(&self) -> [i32; 3] {
        let c = sin(self.pitch + 1024);
        [
            sin(self.yaw) * c / S,
            sin(self.pitch),
            sin(self.yaw + 1024) * c / S,
        ]
    }

    pub fn camera(&self) -> [f32; 6] {
        let [x, y, z] = add(self.p, [0, EYE, 0]);
        let [a, b, c] = self.direction();
        [x, y, z, a, b, c].map(|n| n as f32 / S as f32)
    }

    /// Whether the crosshair reaches a block above the protected bottom layer.
    pub fn has_break_target(&self) -> bool {
        self.edit_hit().is_some_and(|(target, _)| target[1] > 0)
    }

    fn edit_hit(&self) -> Option<([i32; 3], [i32; 3])> {
        let o = add(self.p, [0, EYE, 0]);
        let d = self.direction();
        let mut previous = cell(o);
        for t in (32..=6 * S).step_by(32) {
            let target = cell(add(o, d.map(|v| v * t / S)));
            if target == previous {
                continue;
            }
            if matches!(self.voxel(target), 1..=5) {
                return Some((target, previous));
            }
            previous = target;
        }
        None
    }

    pub fn edit(&mut self, action: Edit) -> bool {
        let Some((target, previous)) = self.edit_hit() else {
            return false;
        };
        let (q, value) = match action {
            Edit::Break if target[1] > 0 => (target, 0),
            Edit::Break => return false,
            Edit::Place(b) => (previous, b as u8),
        };
        let Some(i) = index(q) else {
            return false;
        };
        let old = self.voxels[i];
        self.voxels[i] = value;
        if self.collides(self.p) {
            self.voxels[i] = old;
            return false;
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn save(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(SAVE_BYTES);
        bytes.extend(MAGIC);
        for n in self.p.into_iter().chain([self.vy, self.yaw, self.pitch]) {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend(&self.voxels);
        bytes
    }

    pub fn load(data: &[u8]) -> Option<Self> {
        if data.len() != SAVE_BYTES || &data[..4] != MAGIC || data[28..].iter().any(|&v| v > 6) {
            return None;
        }
        let [x, y, z, vy, yaw, pitch] = std::array::from_fn(|i| {
            i32::from_le_bytes(data[4 + i * 4..8 + i * 4].try_into().unwrap())
        });
        if !(R..W * S - R).contains(&x)
            || !(R..W * S - R).contains(&z)
            || !(0..(H + 8) * S).contains(&y)
            || !(-280..=169).contains(&vy)
            || !(0..4096).contains(&yaw)
            || !(-995..=995).contains(&pitch)
        {
            return None;
        }
        let game = Self {
            voxels: data[28..].to_vec(),
            p: [x, y, z],
            vy,
            yaw,
            pitch,
            revision: 1,
        };
        (!game.collides(game.p)).then_some(game)
    }

    pub fn mesh(&self, out: &mut Vec<f32>) {
        // Face corners ordered counter-clockwise from outside.
        const FACES: [([i32; 3], [[i32; 3]; 4], f32); 6] = [
            (
                [1, 0, 0],
                [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]],
                0.80,
            ),
            (
                [-1, 0, 0],
                [[0, 0, 1], [0, 1, 1], [0, 1, 0], [0, 0, 0]],
                0.68,
            ),
            (
                [0, 1, 0],
                [[0, 1, 1], [1, 1, 1], [1, 1, 0], [0, 1, 0]],
                1.00,
            ),
            (
                [0, -1, 0],
                [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]],
                0.56,
            ),
            (
                [0, 0, 1],
                [[1, 0, 1], [1, 1, 1], [0, 1, 1], [0, 0, 1]],
                0.88,
            ),
            (
                [0, 0, -1],
                [[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 0, 0]],
                0.72,
            ),
        ];
        const COLORS: [[f32; 3]; 6] = [
            [0.83, 0.56, 0.29],
            [0.66, 0.36, 0.25],
            [0.90, 0.79, 0.58],
            [0.46, 0.26, 0.18],
            [0.22, 0.68, 0.56],
            [0.16, 0.51, 0.54],
        ];
        out.clear();
        for z in 0..W {
            for x in 0..W {
                for y in 0..H {
                    let p = [x, y, z];
                    let b = self.voxel(p);
                    if b == 0 {
                        continue;
                    }
                    let tint = 0.91 + (hash(x + y * 17, z, 71) % 13) as f32 * 0.012;
                    for (n, corners, shade) in FACES {
                        let neighbor = self.voxel(add(p, n));
                        if neighbor != 0 && (neighbor != 6 || b == 6) {
                            continue;
                        }
                        let color = COLORS[b as usize - 1].map(|v| v * shade * tint);
                        for i in [0, 1, 2, 0, 2, 3] {
                            out.extend(add(p, corners[i]).map(|v| v as f32));
                            out.extend(color);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeatable_replay_and_round_trip() {
        let replay = |g: &mut Game| {
            for i in 0..600 {
                g.tick(i % 3 - 1, i % 5 - 2, i % 23 == 0);
                if i % 9 == 0 {
                    g.look(i % 40 - 20, 1);
                }
                if i % 13 == 0 {
                    g.edit(Edit::Break);
                }
            }
        };
        let mut a = Game::new(87);
        let mut b = Game::load(&a.save()).unwrap();
        let c = Game::new(88);
        assert_ne!(a.save(), c.save());
        replay(&mut a);
        replay(&mut b);
        assert_eq!(a.save(), b.save());
        assert_eq!(Game::load(&a.save()).unwrap().save(), a.save());
    }

    #[test]
    fn collision_jump_and_edits() {
        let mut g = Game::new(17);
        let original_y = g.p[1];
        g.tick(0, 0, true);
        assert!(g.p[1] > original_y);
        for _ in 0..90 {
            g.tick(0, 0, false);
        }
        assert_eq!(g.p[1], original_y);
        g.look(0, 500);
        let first = g.revision();
        assert!(g.edit(Edit::Break));
        assert_eq!(g.revision(), first + 1);
        assert!(g.edit(Edit::Place(Block::Teal)));
        assert_eq!(g.revision(), first + 2);
        for _ in 0..600 {
            g.tick(1, 0, false);
        }
        assert!(!g.collides(g.p));
        assert!(g.p[0] < W * S);
    }

    #[test]
    fn jump_stops_at_a_low_ceiling_only_when_the_body_overlaps_it() {
        let mut fixture = Game::new(0);
        fixture.voxels.fill(0);
        for x in [20, 21] {
            fixture.voxels[index([x, 9, 20]).unwrap()] = Block::Ochre as u8;
        }
        fixture.voxels[index([21, 12, 20]).unwrap()] = Block::Timber as u8;
        let ceiling_limit = 12 * S - BODY;

        for (overlap, offset) in [(false, 0), (true, 1)] {
            let mut game = fixture.clone();
            let grounded = [21 * S - R + offset, 10 * S, 20 * S + S / 2];
            game.p = grounded;
            let mut peak = grounded[1];
            for tick in 0..60 {
                game.tick(0, 0, tick == 0);
                assert!(!game.collides(game.p), "overlap={overlap}, tick={tick}");
                assert_eq!([game.p[0], game.p[2]], [grounded[0], grounded[2]]);
                peak = peak.max(game.p[1]);
            }
            if overlap {
                assert_eq!(peak, ceiling_limit, "jump must stop at exact contact");
            } else {
                assert!(
                    peak > ceiling_limit,
                    "a neighboring ceiling must not stop the jump"
                );
            }
            assert_eq!(game.p, grounded);
            assert_eq!(game.vy, 0);
        }
    }

    #[test]
    fn forward_and_backward_follow_the_camera_heading() {
        for (quarter_turn, [dx, dz]) in [(false, [0, 77]), (true, [77, 0])] {
            for direction in [-1, 1] {
                let mut g = Game::new(0);
                g.voxels.fill(0);
                g.p = [20 * S, 10 * S, 20 * S];
                if quarter_turn {
                    g.look(512, 0);
                }
                let [x, _, z] = g.p;
                g.tick(0, direction, false);
                assert_eq!([g.p[0] - x, g.p[2] - z], [dx * direction, dz * direction]);
            }
        }
    }

    #[test]
    fn validates_save_before_restore() {
        let mut b = Game::new(3).save();
        assert!(Game::load(&b[..b.len() - 1]).is_none());
        b[0] = 0;
        assert!(Game::load(&b).is_none());
        b[0] = MAGIC[0];
        b[4..8].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(Game::load(&b).is_none());
        b = Game::new(3).save();
        b[28] = 7;
        assert!(Game::load(&b).is_none());
    }

    #[test]
    fn many_seeded_command_sequences_keep_legal_states() {
        for seed in 0..32 {
            let mut g = Game::new(seed);
            for tick in 0..400 {
                let bits = hash(tick, seed as i32, 93);
                g.look((bits as i32 % 41) - 20, (bits as i32 % 23) - 11);
                g.tick(
                    ((bits >> 4) % 3) as i32 - 1,
                    ((bits >> 8) % 3) as i32 - 1,
                    bits.is_multiple_of(7),
                );
                if tick % 7 == 0 {
                    g.edit(if bits & 1 == 0 {
                        Edit::Break
                    } else {
                        Edit::Place(Block::Timber)
                    });
                }
                assert!(!g.collides(g.p));
                if tick % 128 == 0 {
                    let save = g.save();
                    assert_eq!(Game::load(&save).unwrap().save(), save);
                }
            }
        }
    }

    #[test]
    fn replay_is_unchanged_by_midgame_save_and_resume() {
        for seed in [0, 1, 17, 87, 88, 101, 1717, u32::MAX] {
            let mut uninterrupted = Game::new(seed);
            let initial = uninterrupted.save();
            let mut resumed = uninterrupted.clone();

            for tick in 0..240 {
                let bits = hash(tick, seed as i32, 0xe63a_12c9);
                let advance = |g: &mut Game| match tick {
                    0 => {
                        g.tick(0, 0, true);
                        assert!(g.vy > 0, "seed {seed}: airborne checkpoint");
                    }
                    1..=44 => g.tick(0, 0, false),
                    45 => {
                        g.look(0, 500);
                        assert!(g.edit(Edit::Break), "seed {seed}: spawn edit");
                    }
                    _ => {
                        g.look((bits % 41) as i32 - 20, ((bits >> 8) % 23) as i32 - 11);
                        g.tick(
                            ((bits >> 4) % 3) as i32 - 1,
                            ((bits >> 12) % 3) as i32 - 1,
                            bits.is_multiple_of(19),
                        );
                        if tick % 13 == 0 {
                            g.edit(if bits & 1 == 0 {
                                Edit::Break
                            } else {
                                Edit::Place(Block::Chalk)
                            });
                        }
                    }
                };
                advance(&mut uninterrupted);
                advance(&mut resumed);

                if matches!(tick, 0 | 17 | 45 | 83 | 147 | 239) {
                    let checkpoint = resumed.save();
                    if tick == 45 {
                        assert!(
                            checkpoint[28..] != initial[28..],
                            "seed {seed}: edited terrain"
                        );
                    }
                    assert!(
                        checkpoint == uninterrupted.save(),
                        "seed {seed}: replay diverged at tick {tick}"
                    );
                    if tick != 239 {
                        resumed = Game::load(&checkpoint)
                            .unwrap_or_else(|| panic!("seed {seed}: rejected save at tick {tick}"));
                        assert!(
                            resumed.save() == checkpoint,
                            "seed {seed}: save changed on reload at tick {tick}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn break_target_matches_the_first_editable_voxel_without_mutating() {
        let mut g = Game::new(0);
        g.voxels.fill(0);
        g.p = [10 * S + S / 2, S, 10 * S + S / 2];
        g.pitch = 0;
        for (z, block) in [(13, Block::Clay), (15, Block::Ochre)] {
            g.voxels[index([10, 2, z]).unwrap()] = block as u8;
        }
        let before = g.save();
        let revision = g.revision();
        assert!(g.has_break_target());
        assert_eq!(g.save(), before);
        assert_eq!(g.revision(), revision);
        assert!(g.edit(Edit::Break));
        assert_eq!(g.voxel([10, 2, 13]), 0);
        assert!(g.has_break_target());
        assert!(g.edit(Edit::Break));
        assert_eq!(g.voxel([10, 2, 15]), 0);
        assert!(!g.has_break_target());
        g.voxels[index([10, 2, 18]).unwrap()] = Block::Clay as u8;
        assert!(
            !g.has_break_target(),
            "solid terrain beyond reach is not a target"
        );
        assert!(!g.edit(Edit::Break));
    }

    #[test]
    fn protected_floor_and_blocked_placement_are_no_ops() {
        let mut g = Game::new(0);
        g.voxels.fill(0);
        g.p = [10 * S + S / 2, S, 10 * S + S / 2];
        g.voxels[index([10, 0, 10]).unwrap()] = Block::Chalk as u8;
        g.pitch = -995;
        let before = g.save();
        let revision = g.revision();
        assert!(!g.has_break_target());
        assert!(!g.edit(Edit::Break), "the bottom layer is protected");
        assert!(
            !g.edit(Edit::Place(Block::Ochre)),
            "placing would intersect the player"
        );
        assert_eq!(g.save(), before);
        assert_eq!(g.revision(), revision);

        g.pitch = 995;
        assert!(
            !g.edit(Edit::Break),
            "aiming at the empty sky has no target"
        );
        assert_eq!(g.revision(), revision);
    }

    #[test]
    fn collision_rejects_crossing_each_world_boundary() {
        let mut g = Game::new(0);
        g.voxels.fill(0);
        let centre = 10 * S + S / 2;
        let upper_eye_room = (H + 9) * S - BODY;
        for (legal, outside) in [
            ([R, S, centre], [R - 1, S, centre]),
            ([centre, 0, centre], [centre, -1, centre]),
            ([centre, S, R], [centre, S, R - 1]),
            ([W * S - R, S, centre], [W * S - R + 1, S, centre]),
            ([centre, S, W * S - R], [centre, S, W * S - R + 1]),
            (
                [centre, upper_eye_room, centre],
                [centre, upper_eye_room + 1, centre],
            ),
        ] {
            assert!(
                !g.collides(legal),
                "rejected boundary-adjacent pose {legal:?}"
            );
            assert!(g.collides(outside), "accepted outside pose {outside:?}");
        }
    }

    #[test]
    fn camera_uses_eye_height_and_cardinal_look_direction() {
        let mut g = Game::new(87);
        g.p = [10 * S, 3 * S, 8 * S];
        g.pitch = 0;
        let eye = 3.0 + EYE as f32 / S as f32;
        assert_eq!(g.camera(), [10.0, eye, 8.0, 0.0, 0.0, 1.0]);
        g.look(512, 0);
        assert_eq!(g.camera(), [10.0, eye, 8.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn placing_above_the_top_layer_is_rejected_without_changing_the_world() {
        let mut g = Game::new(0);
        g.voxels.fill(0);
        g.p = [10 * S + S / 2, (H + 1) * S, 10 * S + S / 2];
        g.pitch = -995;
        let top = index([10, H - 1, 10]).unwrap();
        g.voxels[top] = Block::Chalk as u8;

        let before = g.save();
        let revision = g.revision();
        assert!(!g.edit(Edit::Place(Block::Ochre)));
        assert_eq!(g.save(), before);
        assert_eq!(g.revision(), revision);

        // The ray hit a real block: it is placement that crosses the boundary.
        assert!(g.edit(Edit::Break));
        assert_eq!(g.voxels[top], 0);
        assert_eq!(g.revision(), revision + 1);
    }

    #[test]
    fn invalid_pose_metadata_and_embedded_player_are_rejected() {
        let g = Game::new(3);
        let good = g.save();
        for (offset, value) in [(8, -1_i32), (12, W * S), (16, -281), (20, 4096), (24, 996)] {
            let mut invalid = good.clone();
            invalid[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(
                Game::load(&invalid).is_none(),
                "accepted invalid field at {offset}"
            );
        }
        let mut embedded = good;
        embedded[28 + index(cell(g.p)).unwrap()] = Block::Ochre as u8;
        assert!(Game::load(&embedded).is_none());
    }

    #[test]
    fn mesher_removes_shared_faces_and_winds_exterior_outward() {
        let mut g = Game::new(0);
        g.voxels.fill(0);
        let mut mesh = Vec::new();
        g.voxels[index([10, 5, 10]).unwrap()] = Block::Ochre as u8;
        g.mesh(&mut mesh);
        assert_eq!(mesh.len(), 36 * 6);
        let center = [10.5, 5.5, 10.5];
        for triangle in mesh.as_chunks::<18>().0 {
            let a: [f32; 3] = std::array::from_fn(|i| triangle[6 + i] - triangle[i]);
            let b: [f32; 3] = std::array::from_fn(|i| triangle[12 + i] - triangle[i]);
            let n = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            let outward: f32 = (0..3).map(|i| n[i] * (triangle[i] - center[i])).sum();
            assert!(outward > 0.0);
        }
        g.voxels[index([11, 5, 10]).unwrap()] = Block::Teal as u8;
        g.mesh(&mut mesh);
        assert_eq!(mesh.len(), 60 * 6, "one shared face removed from each cube");
    }

    #[test]
    fn mesh_is_repeatable_and_well_formed() {
        let g = Game::new(73);
        let mut a = Vec::new();
        g.mesh(&mut a);
        assert!(!a.is_empty());
        assert_eq!(a.len() % 18, 0);
        assert!(a.iter().all(|n| n.is_finite()));
        let b = a.clone();
        g.mesh(&mut a);
        assert_eq!(a, b);
    }
}
