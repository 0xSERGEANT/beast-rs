//! Chess rules of the beast-rs engine.
//!
//! [`types`] is layer 0: chess concepts as newtypes and enums that know nothing about how the board
//! is stored.
//!
//! Layer 1, the board representation, is private to the crate: `bitboard`, `attacks`, `zobrist`
//! and `board_state` are `pub(crate)`, so bitboards never leave `beast-core`.
//!
//! [`position`] is layer 2: [`position::Position`] is the only public access to the chess rules,
//! and it answers in layer 0 types.

#![warn(clippy::missing_docs_in_private_items)]

pub mod position;
pub mod types;

pub(crate) mod attacks;
pub(crate) mod bitboard;
pub(crate) mod board_state;
#[cfg(test)]
mod generator;
#[cfg(test)]
pub(crate) mod testing;
pub(crate) mod zobrist;
