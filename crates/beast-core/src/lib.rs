//! Chess rules of the beast-rs engine.
//!
//! [`types`] is layer 0: chess concepts as newtypes and enums that know nothing about how the board
//! is stored.
//!
//! Layer 1, the board representation, is private to the crate: `bitboard`, `attacks`, `zobrist`
//! and `board_state` are `pub(crate)`, so bitboards never leave `beast-core`.

#![warn(clippy::missing_docs_in_private_items)]

pub mod types;

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the Position API (layer 2) is the first user of layer 1"
    )
)]
pub(crate) mod attacks;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the Position API (layer 2) is the first user of layer 1"
    )
)]
pub(crate) mod bitboard;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the Position API (layer 2) is the first user of layer 1"
    )
)]
pub(crate) mod board_state;
#[cfg(test)]
mod generator;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the Position API (layer 2) is the first user of layer 1"
    )
)]
pub(crate) mod zobrist;
