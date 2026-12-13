//! Layer 4 of the beast-rs engine: search.
//!
//! [`Searcher`] is generic over an [`Evaluator`](beast_eval::Evaluator) and a [`SearchPolicy`]
//! (ADR 0003): it knows the position only through the Position API, the evaluation only through
//! its trait, and the style only through the policy. It searches with iterative deepening and
//! principal variation search, a transposition table and ordered moves, single-threaded and
//! reproducible under a node limit (ADR 0010, ADR 0035).

#![warn(clippy::missing_docs_in_private_items)]

mod driver;
mod ordering;
mod policy;
mod pvs;
mod qsearch;
mod tables;
#[cfg(test)]
mod tactics;
#[cfg(test)]
mod testing;
mod tt;

pub use driver::{IterationInfo, Limits, SearchObserver, SearchResult, Searcher};
pub use policy::{ClassicalPolicy, MoveFacts, SearchPolicy};
