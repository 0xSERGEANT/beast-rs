//! [`SearchPolicy`], the extension point through which a style changes the search, and
//! [`ClassicalPolicy`], the classical engine.

use beast_core::types::{Color, Score};

/// The decisions of the search that a style may change. Every method has the default of the
/// classical engine, so a policy overrides only what it changes.
pub trait SearchPolicy {
    /// The score of a draw from the perspective of `us`, the side to move at the root of the
    /// search (ADR 0038); the search negates it where the other side moves. The default is
    /// [`Score::DRAW`]; a contempt makes it negative.
    fn draw_score(&self, us: Color) -> Score {
        let _ = us;
        Score::DRAW
    }
}

/// The classical engine: every decision of [`SearchPolicy`] at its default.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassicalPolicy;

/// Every method at its default.
impl SearchPolicy for ClassicalPolicy {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The classical engine scores a draw as zero for both sides.
    #[test]
    fn classical_draw_is_zero() {
        for color in [Color::White, Color::Black] {
            assert_eq!(ClassicalPolicy.draw_score(color), Score::DRAW);
        }
    }
}
