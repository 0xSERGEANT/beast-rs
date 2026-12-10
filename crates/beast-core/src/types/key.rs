//! `Key`: the Zobrist key of a position as an opaque value (ADR 0024). Only `beast-core` builds
//! one; code above the Position API can compare, hash and store keys, and read their bits for the
//! transposition table, but cannot make a key from a number or do arithmetic with it.

/// The Zobrist key of a position: equal positions have equal keys.
///
/// It is a separate type from `u64`, as [`Depth`](super::Depth) is from [`Ply`](super::Ply), so a
/// key cannot be mixed up with a node count or a seed. [`Key::get`] returns the bits, for the
/// index and the check value of the transposition table.
///
/// Only `beast-core` builds a key:
///
/// ```compile_fail
/// use beast_core::types::Key;
///
/// let _ = Key::new(0);
/// ```
///
/// and a key does not take part in arithmetic:
///
/// ```compile_fail
/// use beast_core::position::Position;
///
/// let _ = Position::startpos().key() + 1_u64;
/// ```
///
/// Its bits are available through [`Key::get`]:
///
/// ```
/// use beast_core::position::Position;
///
/// let key = Position::startpos().key();
/// assert_eq!(key, Position::startpos().key());
/// let _index = key.get() % 1024;
/// ```
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Key(u64);

impl Key {
    /// The key with these bits; only `beast-core` computes keys.
    pub(crate) const fn new(bits: u64) -> Self {
        Self(bits)
    }

    /// The 64 bits of the key.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    //! The bits of a key come back unchanged.

    use super::*;

    /// `get` returns the bits the key was built from.
    #[test]
    fn get_returns_the_bits() {
        for bits in [0, 1, u64::MAX, 0x6265_6173_745f_7273] {
            assert_eq!(Key::new(bits).get(), bits);
        }
    }
}
