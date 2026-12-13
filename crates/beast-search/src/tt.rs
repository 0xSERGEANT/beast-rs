//! The transposition table (ADR 0036): one 12-byte entry per slot, found by the low bits of the
//! key and checked by its high 32 bits, replaced in favor of depth within one search, with mate
//! scores stored as their distance from the position.

use beast_core::types::{Depth, Key, Move, Ply, Score};

/// The bytes in a megabyte, for the size given in megabytes.
const MEGABYTE: usize = 1 << 20;

/// The number of generations before they wrap: the 6 bits of [`Entry::flags`] above the bound.
const GENERATIONS: u8 = 64;

/// How a stored score bounds the true score of its position.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    /// The score is exact.
    Exact,
    /// The true score is at least the score: the search failed high.
    Lower,
    /// The true score is at most the score: the search failed low.
    Upper,
}

impl Bound {
    /// The two bits of the bound in [`Entry::flags`]; zero marks an empty entry.
    const fn bits(self) -> u8 {
        match self {
            Self::Exact => 1,
            Self::Lower => 2,
            Self::Upper => 3,
        }
    }

    /// The bound of the two bits `bits`; `None` for an empty entry.
    const fn from_bits(bits: u8) -> Option<Self> {
        match bits & 0b11 {
            1 => Some(Self::Exact),
            2 => Some(Self::Lower),
            3 => Some(Self::Upper),
            _ => None,
        }
    }
}

/// What the table knows about a position.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Probe {
    /// The best move found, if any; the caller checks it with `is_legal` before playing it.
    pub(crate) mv: Option<Move>,
    /// The score, with a mate counted from the root of the current search.
    pub(crate) score: Score,
    /// The depth the score was searched to.
    pub(crate) depth: Depth,
    /// How the score bounds the true score.
    pub(crate) bound: Bound,
}

/// One slot of the table: 12 bytes with alignment.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
struct Entry {
    /// The high 32 bits of the key.
    check: u32,
    /// The bits of the best move; zero for none, since no move goes from a square to itself.
    mv: u16,
    /// The score, with a mate counted from this position.
    score: i16,
    /// The depth, clamped to `0..=255`.
    depth: u8,
    /// The bound in the low two bits, zero when empty; the generation in the high six.
    flags: u8,
}

impl Entry {
    /// The generation of the entry.
    const fn generation(self) -> u8 {
        self.flags >> 2
    }
}

/// The transposition table of a [`Searcher`](crate::Searcher).
#[derive(Clone, Debug)]
pub(crate) struct TranspositionTable {
    /// The slots, a power of two of them.
    entries: Vec<Entry>,
    /// The generation of the current search, `0..64`.
    generation: u8,
}

impl TranspositionTable {
    /// An empty table of the largest power of two of entries that fits in `megabytes`, and at
    /// least one.
    pub(crate) fn new(megabytes: usize) -> Self {
        let fit = megabytes.saturating_mul(MEGABYTE) / size_of::<Entry>();
        let len = if fit == 0 { 1 } else { 1 << fit.ilog2() };
        Self {
            entries: vec![Entry::default(); len],
            generation: 0,
        }
    }

    /// The number of slots.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Starts a new search: entries of earlier searches become replaceable.
    pub(crate) const fn new_search(&mut self) {
        self.generation = (self.generation + 1) % GENERATIONS;
    }

    /// Empties every slot and resets the generation.
    pub(crate) fn clear(&mut self) {
        self.entries.fill(Entry::default());
        self.generation = 0;
    }

    /// The slot of `key` and the check bits it must hold.
    fn slot(&self, key: Key) -> (usize, u32) {
        let mask = self.entries.len() as u64 - 1;
        // Invariant: the index is masked below the length, a `usize`, and the check is the high
        // half of a `u64`.
        let index = usize::try_from(key.get() & mask).expect("masked below the length");
        let check = u32::try_from(key.get() >> 32).expect("the high 32 bits");
        (index, check)
    }

    /// What the table knows about the position of `key`, `ply` plies from the root.
    pub(crate) fn probe(&self, key: Key, ply: Ply) -> Option<Probe> {
        let (index, check) = self.slot(key);
        let entry = self.entries[index];
        let bound = Bound::from_bits(entry.flags)?;
        if entry.check != check {
            return None;
        }
        Some(Probe {
            mv: (entry.mv != 0).then(|| Move::from_bits(entry.mv)),
            score: from_storage(entry.score, ply),
            depth: Depth::new(i32::from(entry.depth)),
            bound,
        })
    }

    /// Stores the result of a search of the position of `key`, `ply` plies from the root, unless
    /// the slot holds a deeper entry of another position from this search. A store without a
    /// move keeps the move already stored for the same position.
    pub(crate) fn store(
        &mut self,
        key: Key,
        ply: Ply,
        mv: Option<Move>,
        score: Score,
        depth: Depth,
        bound: Bound,
    ) {
        let (index, check) = self.slot(key);
        let old = self.entries[index];
        // Invariant: the clamp keeps the depth in `0..=255`.
        let depth = u8::try_from(depth.get().clamp(0, 255)).expect("clamped to a byte");
        let same = Bound::from_bits(old.flags).is_some() && old.check == check;
        let replace = Bound::from_bits(old.flags).is_none()
            || old.generation() != self.generation
            || same
            || depth >= old.depth;
        if !replace {
            return;
        }
        let kept = if same { old.mv } else { 0 };
        self.entries[index] = Entry {
            check,
            mv: mv.map_or(kept, Move::bits),
            score: to_storage(score, ply),
            depth,
            flags: bound.bits() | self.generation << 2,
        };
    }
}

/// The stored form of `score` found `ply` plies from the root: a mate counted from the position
/// rather than the root.
fn to_storage(score: Score, ply: Ply) -> i16 {
    let ply = i32::from(ply.get());
    let value = score.get();
    let stored = if !score.is_mate() {
        value
    } else if value > 0 {
        value + ply
    } else {
        value - ply
    };
    // Invariant: a mate found `ply` plies from the root is at least `ply` plies away, so the
    // stored value stays within ±32 000, which fits in an `i16` (ADR 0013).
    i16::try_from(stored).expect("a score fits in an i16")
}

/// The score of the stored value `stored` read `ply` plies from the root: a mate counted from the
/// root again.
fn from_storage(stored: i16, ply: Ply) -> Score {
    let ply = i32::from(ply.get());
    let value = i32::from(stored);
    // Invariant: a stored value is a score within ±32 000, and so is a mate moved by at most
    // `Ply::MAX` toward zero.
    let raw = Score::from_raw(value).expect("a stored score");
    let value = if !raw.is_mate() {
        value
    } else if value > 0 {
        value - ply
    } else {
        value + ply
    };
    Score::from_raw(value).expect("a mate moved toward zero")
}

#[cfg(test)]
mod tests {
    use super::*;
    use beast_core::position::Position;

    /// The key of a position, as the table gets it.
    fn key(fen: &str) -> Key {
        crate::testing::position(fen).key()
    }

    /// `plies` as a `Ply`.
    fn ply(plies: u16) -> Ply {
        Ply::new(plies).unwrap_or(Ply::MAX)
    }

    /// The key of the starting position.
    fn start() -> Key {
        Position::startpos().key()
    }

    /// An entry is 12 bytes, and the table is the largest power of two that fits.
    #[test]
    fn sizes() {
        assert_eq!(size_of::<Entry>(), 12);
        assert_eq!(TranspositionTable::new(0).len(), 1);
        let table = TranspositionTable::new(1);
        assert_eq!(table.len(), 65_536);
        assert!(table.len() * 12 <= MEGABYTE && table.len() * 24 > MEGABYTE);
        assert_eq!(TranspositionTable::new(16).len(), 1 << 20);
    }

    /// A stored entry is found under its key, not under another, and `clear` removes it.
    #[test]
    fn store_and_probe() {
        let mut table = TranspositionTable::new(1);
        let mv = Move::from_bits(0x0C1C);
        table.store(
            start(),
            ply(2),
            Some(mv),
            Score::cp(35),
            Depth::new(4),
            Bound::Lower,
        );
        let probe = table.probe(start(), ply(5));
        assert_eq!(
            probe,
            Some(Probe {
                mv: Some(mv),
                score: Score::cp(35),
                depth: Depth::new(4),
                bound: Bound::Lower
            })
        );
        assert_eq!(
            table.probe(key("4k3/8/8/8/8/8/8/4K3 w - - 0 1"), ply(0)),
            None
        );
        table.clear();
        assert_eq!(table.probe(start(), ply(0)), None);
    }

    /// In a table of one slot every key shares it: a shallower entry of another position does
    /// not replace a deeper one of the same search, but of a new search it does; the same
    /// position always replaces, and keeps its move when the new entry has none.
    #[test]
    fn replacement() {
        let mut table = TranspositionTable::new(0);
        let other = key("4k3/8/8/8/8/8/8/4K3 w - - 0 1");
        let mv = Some(Move::from_bits(0x0C1C));
        table.store(
            start(),
            ply(0),
            mv,
            Score::cp(10),
            Depth::new(6),
            Bound::Exact,
        );
        table.store(
            other,
            ply(0),
            None,
            Score::cp(20),
            Depth::new(5),
            Bound::Exact,
        );
        assert!(table.probe(other, ply(0)).is_none());
        assert!(table.probe(start(), ply(0)).is_some());
        table.store(
            start(),
            ply(0),
            None,
            Score::cp(30),
            Depth::new(1),
            Bound::Upper,
        );
        let same = table.probe(start(), ply(0));
        assert_eq!(
            same.map(|p| (p.mv, p.score, p.depth)),
            Some((mv, Score::cp(30), Depth::ONE))
        );
        table.store(
            other,
            ply(0),
            None,
            Score::cp(20),
            Depth::new(1),
            Bound::Exact,
        );
        assert!(table.probe(other, ply(0)).is_some(), "equal depth replaces");
        table.store(
            start(),
            ply(0),
            mv,
            Score::cp(10),
            Depth::new(9),
            Bound::Exact,
        );
        table.new_search();
        table.store(
            other,
            ply(0),
            None,
            Score::cp(20),
            Depth::ZERO,
            Bound::Exact,
        );
        assert!(
            table.probe(other, ply(0)).is_some(),
            "an older search is replaced"
        );
    }

    /// A mate is stored as its distance from the position and read back from the root at any
    /// ply; other scores are stored as they are.
    #[test]
    fn mates_move_with_the_ply() {
        let mut table = TranspositionTable::new(1);
        // Found three plies from the root: the side to move there mates in two more plies.
        let mate = Score::mate_in(ply(5));
        table.store(start(), ply(3), None, mate, Depth::new(2), Bound::Exact);
        let at =
            |table: &TranspositionTable, plies| table.probe(start(), ply(plies)).map(|p| p.score);
        assert_eq!(at(&table, 3), Some(mate));
        assert_eq!(at(&table, 1), Some(Score::mate_in(ply(3))));
        table.store(
            start(),
            ply(4),
            None,
            -Score::mate_in(ply(4)),
            Depth::ONE,
            Bound::Exact,
        );
        assert_eq!(at(&table, 6), Some(-Score::mate_in(ply(6))));
        table.store(
            start(),
            ply(4),
            None,
            Score::cp(-500),
            Depth::ONE,
            Bound::Exact,
        );
        assert_eq!(at(&table, 9), Some(Score::cp(-500)));
        assert_eq!(to_storage(Score::mate_in(ply(7)), ply(7)), 32_000);
    }

    /// Generations wrap after 64 searches.
    #[test]
    fn generations_wrap() {
        let mut table = TranspositionTable::new(0);
        for _ in 0..GENERATIONS {
            table.new_search();
        }
        assert_eq!(table.generation, 0);
        table.new_search();
        table.clear();
        assert_eq!(table.generation, 0);
    }
}
