//! Layer 0: domain types. Every concept is a newtype or an enum, so a [`Square`] cannot be mixed
//! up with an arbitrary `u8`, and an invalid value cannot be constructed.

mod castling;
mod color;
mod depth;
mod key;
mod moves;
mod piece;
#[cfg(test)]
pub(crate) mod proptest;
mod score;
mod square;
mod square_set;
mod tapered;

pub(crate) use castling::CastlingPath;
pub use castling::{CastlingRights, Side};
pub use color::Color;
pub use depth::{Depth, Ply};
pub use key::Key;
pub use moves::{Move, MoveKind, MoveList};
pub use piece::{Piece, PieceKind};
pub use score::Score;
pub use square::{File, Rank, Square};
pub use square_set::SquareSet;
pub use tapered::{Phase, TaperedScore};
