//! Generation of the layer 1 tables: knight, king and pawn attacks, magic numbers and attack tables
//! for bishops and rooks, and Zobrist keys.
//!
//! `build.rs` includes this file to write the tables into `OUT_DIR`, and the tests of `beast-core`
//! include it to check the generation itself. A build script cannot depend on the crate it builds,
//! so the code here works on raw `u64` masks and square indices `0..64` (a1 = 0, h8 = 63) and uses
//! only `std`. Every random number comes from [`Rng`] seeded with [`SEED`], so every build produces
//! the same tables.

/// The seed of the table generator: the ASCII bytes of `beast_rs`.
pub(crate) const SEED: u64 = 0x6265_6173_745f_7273;

/// `SplitMix64`, a small deterministic generator of 64-bit numbers.
pub(crate) struct Rng(u64);

impl Rng {
    /// A generator that starts from `seed`.
    pub(crate) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// The next number of the sequence.
    pub(crate) const fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number with about one bit in eight set: good magic candidates are sparse.
    const fn sparse_u64(&mut self) -> u64 {
        self.next_u64() & self.next_u64() & self.next_u64()
    }
}

/// A piece that attacks along lines until the first blocker.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Slider {
    /// Diagonal lines.
    Bishop,
    /// File and rank lines.
    Rook,
}

impl Slider {
    /// The four directions of the slider as `(file step, rank step)`.
    const fn directions(self) -> [(i8, i8); 4] {
        match self {
            Self::Bishop => [(1, 1), (1, -1), (-1, 1), (-1, -1)],
            Self::Rook => [(1, 0), (-1, 0), (0, 1), (0, -1)],
        }
    }
}

/// The magic multiplication data of one square: `((occupied & mask) * magic) >> shift` indexes the
/// attack table from `offset` on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct MagicEntry {
    /// The squares whose occupancy changes the attack set: the rays without their last square.
    pub(crate) mask: u64,
    /// The multiplier that maps every occupancy of `mask` to a distinct table index.
    pub(crate) magic: u64,
    /// `64 - mask.count_ones()`: the shift that keeps the index bits.
    pub(crate) shift: u32,
    /// The index of this square's first entry in the shared attack table.
    pub(crate) offset: usize,
}

/// Every table of layer 1.
pub(crate) struct Tables {
    /// Bishop magics by square.
    pub(crate) bishop_magics: [MagicEntry; 64],
    /// Rook magics by square.
    pub(crate) rook_magics: [MagicEntry; 64],
    /// Attack sets of bishops and rooks for every relevant occupancy, addressed through the magics.
    pub(crate) slider_attacks: Vec<u64>,
    /// Knight attacks by square.
    pub(crate) knight_attacks: [u64; 64],
    /// King attacks by square.
    pub(crate) king_attacks: [u64; 64],
    /// Pawn attacks by color (0 = White, 1 = Black) and square.
    pub(crate) pawn_attacks: [[u64; 64]; 2],
    /// Zobrist keys.
    pub(crate) zobrist: ZobristKeys,
}

/// The random keys whose XOR forms the Zobrist key of a position.
pub(crate) struct ZobristKeys {
    /// One key per piece (`color * 6 + kind`) and square.
    pub(crate) pieces: [[u64; 64]; 12],
    /// One key per combination of the four castling rights; the XOR of the keys of the rights it
    /// holds, so the empty combination is 0.
    pub(crate) castling: [u64; 16],
    /// One key per file of the en passant square.
    pub(crate) en_passant: [u64; 8],
    /// The key added to the position key when Black is to move.
    pub(crate) side: u64,
}

/// Knight moves as `(file step, rank step)`.
const KNIGHT_STEPS: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];

/// King moves as `(file step, rank step)`.
const KING_STEPS: [(i8, i8); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Pawn captures by color as `(file step, rank step)`: White up, Black down.
const PAWN_STEPS: [[(i8, i8); 2]; 2] = [[(-1, 1), (1, 1)], [(-1, -1), (1, -1)]];

/// Generates every table from [`SEED`].
pub(crate) fn generate() -> Tables {
    let mut rng = Rng::new(SEED);
    let mut slider_attacks = Vec::new();
    let bishop_magics = magics(Slider::Bishop, &mut rng, &mut slider_attacks);
    let rook_magics = magics(Slider::Rook, &mut rng, &mut slider_attacks);
    Tables {
        bishop_magics,
        rook_magics,
        slider_attacks,
        knight_attacks: std::array::from_fn(|sq| leaper_attacks(sq, &KNIGHT_STEPS)),
        king_attacks: std::array::from_fn(|sq| leaper_attacks(sq, &KING_STEPS)),
        pawn_attacks: std::array::from_fn(|color| {
            std::array::from_fn(|sq| leaper_attacks(sq, &PAWN_STEPS[color]))
        }),
        zobrist: zobrist_keys(&mut rng),
    }
}

/// The tables generated once per test run and shared by the tests, because generating them takes
/// seconds in a debug build.
#[cfg(test)]
pub(crate) fn cached() -> &'static Tables {
    static TABLES: std::sync::LazyLock<Tables> = std::sync::LazyLock::new(generate);
    &TABLES
}

/// The square `df` files and `dr` ranks away from `sq`; `None` off the board.
fn step(sq: usize, df: i8, dr: i8) -> Option<usize> {
    let file = (sq % 8).checked_add_signed(isize::from(df))?;
    let rank = (sq / 8).checked_add_signed(isize::from(dr))?;
    (file < 8 && rank < 8).then_some(rank * 8 + file)
}

/// The squares one step away from `sq` in each of `steps`.
fn leaper_attacks(sq: usize, steps: &[(i8, i8)]) -> u64 {
    steps
        .iter()
        .filter_map(|&(df, dr)| step(sq, df, dr))
        .fold(0, |attacks, target| attacks | 1 << target)
}

/// The squares a `slider` on `sq` attacks when `occupied` holds the pieces on the board: each ray
/// up to and including the first occupied square.
pub(crate) fn slider_attacks(slider: Slider, sq: usize, occupied: u64) -> u64 {
    let mut attacks = 0;
    for (df, dr) in slider.directions() {
        let mut current = sq;
        while let Some(next) = step(current, df, dr) {
            attacks |= 1 << next;
            if occupied & 1 << next != 0 {
                break;
            }
            current = next;
        }
    }
    attacks
}

/// The squares whose occupancy changes the attacks of a `slider` on `sq`: every ray without its
/// last square, because a piece on the edge cannot block anything behind it.
pub(crate) fn relevant_mask(slider: Slider, sq: usize) -> u64 {
    let mut mask = 0;
    for (df, dr) in slider.directions() {
        let mut current = sq;
        while let Some(next) = step(current, df, dr) {
            if step(next, df, dr).is_none() {
                break;
            }
            mask |= 1 << next;
            current = next;
        }
    }
    mask
}

/// Every subset of `mask`, from the empty set up, by the carry-rippler trick.
pub(crate) fn subsets(mask: u64) -> Vec<u64> {
    let mut subsets = Vec::with_capacity(1 << mask.count_ones());
    let mut subset = 0_u64;
    loop {
        subsets.push(subset);
        subset = subset.wrapping_sub(mask) & mask;
        if subset == 0 {
            return subsets;
        }
    }
}

/// The table index of `occupied` (already masked) under `magic` and `shift`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the shift leaves at most 12 bits, which fit in usize"
)]
pub(crate) const fn magic_index(occupied: u64, magic: u64, shift: u32) -> usize {
    (occupied.wrapping_mul(magic) >> shift) as usize
}

/// Magic entries for every square of `slider`; their attack tables are appended to `table`.
fn magics(slider: Slider, rng: &mut Rng, table: &mut Vec<u64>) -> [MagicEntry; 64] {
    std::array::from_fn(|sq| {
        let (entry, attacks) = find_magic(slider, sq, table.len(), rng);
        table.extend(attacks);
        entry
    })
}

/// Searches random sparse candidates until one maps every relevant occupancy of `sq` to an index
/// that holds a single attack set. Returns the entry and its attack table.
fn find_magic(slider: Slider, sq: usize, offset: usize, rng: &mut Rng) -> (MagicEntry, Vec<u64>) {
    let mask = relevant_mask(slider, sq);
    let shift = 64 - mask.count_ones();
    let occupancies = subsets(mask);
    let attacks: Vec<u64> = occupancies
        .iter()
        .map(|&occupied| slider_attacks(slider, sq, occupied))
        .collect();
    let mut table = vec![0; occupancies.len()];
    loop {
        let magic = rng.sparse_u64();
        if (mask.wrapping_mul(magic) >> 56).count_ones() < 6 {
            continue;
        }
        table.fill(0);
        let fits = occupancies
            .iter()
            .zip(&attacks)
            .all(|(&occupied, &attack)| {
                let slot = &mut table[magic_index(occupied, magic, shift)];
                if *slot == 0 {
                    *slot = attack;
                }
                *slot == attack
            });
        if fits {
            let entry = MagicEntry {
                mask,
                magic,
                shift,
                offset,
            };
            return (entry, table);
        }
    }
}

/// Zobrist keys drawn from `rng`.
fn zobrist_keys(rng: &mut Rng) -> ZobristKeys {
    let pieces = std::array::from_fn(|_| std::array::from_fn(|_| rng.next_u64()));
    let rights: [u64; 4] = std::array::from_fn(|_| rng.next_u64());
    let castling = std::array::from_fn(|combination| {
        (0..4)
            .filter(|bit| combination & 1 << bit != 0)
            .fold(0, |key, bit| key ^ rights[bit])
    });
    ZobristKeys {
        pieces,
        castling,
        en_passant: std::array::from_fn(|_| rng.next_u64()),
        side: rng.next_u64(),
    }
}

#[cfg(test)]
mod tests {
    //! The generator itself: masks, subsets, collision-free magics, leapers and determinism.

    use super::*;

    /// The index of the square on `file` (a = 0) and `rank` (1 = 0).
    const fn square(file: usize, rank: usize) -> usize {
        rank * 8 + file
    }

    /// Relevant masks leave out the edges: 12 bits for a rook in the corner, 9 for a bishop on d4.
    #[test]
    fn relevant_masks_skip_edges() {
        assert_eq!(relevant_mask(Slider::Rook, square(0, 0)).count_ones(), 12);
        assert_eq!(relevant_mask(Slider::Rook, square(3, 3)).count_ones(), 10);
        assert_eq!(relevant_mask(Slider::Bishop, square(3, 3)).count_ones(), 9);
        assert_eq!(relevant_mask(Slider::Bishop, square(0, 0)).count_ones(), 6);
    }

    /// The carry-rippler visits every subset once, from the empty set up.
    #[test]
    fn subsets_enumerate_every_subset() {
        let mask = 0b1011_0000_0100;
        let all = subsets(mask);
        assert_eq!(all.len(), 16);
        assert_eq!(all[0], 0);
        assert!(all.iter().all(|&subset| subset & !mask == 0));
        let mut sorted = all.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len());
    }

    /// Ray walking stops at and includes the first blocker.
    #[test]
    fn slider_attacks_stop_at_blockers() {
        let a1 = square(0, 0);
        assert_eq!(slider_attacks(Slider::Rook, a1, 0).count_ones(), 14);
        let blocker = 1 << square(0, 3);
        let attacks = slider_attacks(Slider::Rook, a1, blocker);
        assert_ne!(attacks & blocker, 0);
        assert_eq!(attacks & 1 << square(0, 4), 0);
    }

    /// Every magic sends every occupancy of its mask to a table slot holding that occupancy's
    /// attack set, and the per-square tables tile the shared table without gaps.
    #[test]
    fn magics_are_collision_free() {
        let tables = cached();
        let mut expected_offset = 0;
        for (slider, magics) in [
            (Slider::Bishop, &tables.bishop_magics),
            (Slider::Rook, &tables.rook_magics),
        ] {
            for (sq, entry) in magics.iter().enumerate() {
                assert_eq!(entry.mask, relevant_mask(slider, sq));
                assert_eq!(entry.shift, 64 - entry.mask.count_ones());
                assert_eq!(entry.offset, expected_offset);
                for occupied in subsets(entry.mask) {
                    let index = entry.offset + magic_index(occupied, entry.magic, entry.shift);
                    assert_eq!(
                        tables.slider_attacks[index],
                        slider_attacks(slider, sq, occupied)
                    );
                }
                expected_offset += 1 << entry.mask.count_ones();
            }
        }
        assert_eq!(expected_offset, tables.slider_attacks.len());
        assert_eq!(tables.slider_attacks.len(), 5_248 + 102_400);
    }

    /// Leaper tables count the right number of targets in the corner and the center.
    #[test]
    fn leaper_tables() {
        let tables = cached();
        assert_eq!(tables.knight_attacks[square(0, 0)].count_ones(), 2);
        assert_eq!(tables.knight_attacks[square(4, 3)].count_ones(), 8);
        assert_eq!(tables.king_attacks[square(7, 7)].count_ones(), 3);
        assert_eq!(
            tables.pawn_attacks[0][square(4, 1)],
            1 << square(3, 2) | 1 << square(5, 2)
        );
        assert_eq!(tables.pawn_attacks[1][square(0, 6)], 1 << square(1, 5));
    }

    /// The same seed produces the same tables and keys on every run.
    #[test]
    fn generation_is_deterministic() {
        let (first, second) = (cached(), generate());
        assert_eq!(first.bishop_magics, second.bishop_magics);
        assert_eq!(first.rook_magics, second.rook_magics);
        assert_eq!(first.zobrist.pieces, second.zobrist.pieces);
        assert_eq!(first.zobrist.side, second.zobrist.side);
        let mut rng = Rng::new(SEED);
        assert_eq!(rng.next_u64(), Rng::new(SEED).next_u64());
    }
}
