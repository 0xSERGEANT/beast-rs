//! Layer 6 of the beast-rs engine: the composition root.
//!
//! [`Engine`] is the one place that decides which implementations play together: the classical
//! evaluation with its default weights and the classical search policy (ADR 0043). It keeps the
//! position the GUI sent, the options, and the searcher, which it runs on a thread of its own so
//! that the protocol can answer while it searches; the search itself stays single-threaded
//! (ADR 0010). [`time`] turns a `go` request into search limits (ADR 0044), and [`options`]
//! holds the options a GUI can set.

#![warn(clippy::missing_docs_in_private_items)]

mod engine;
pub mod options;
pub mod time;

pub use engine::{Engine, EngineConfig, PositionError, SearchHandle};
// The protocol layer depends on this crate alone (ADR 0001), so the types it reads from a search
// come from here.
pub use beast_core::types::{Depth, Move};
pub use beast_search::{IterationInfo, SearchObserver, SearchResult};
pub use options::OptionError;
pub use time::{GoRequest, TimePolicy};
