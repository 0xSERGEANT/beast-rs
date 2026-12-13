//! The UCI protocol adapter of the beast-rs engine.
//!
//! [`parser`] turns a line of the protocol into a [`Command`], a pure function that is a fuzzing
//! target; [`session`] reads the lines, calls [`beast_engine::Engine`] and prints its answers
//! (ADR 0045). The binary only connects stdin and stdout to a session. The crate depends on
//! `beast-engine` alone.

#![warn(clippy::missing_docs_in_private_items)]

pub mod parser;
pub mod session;

pub use parser::{Command, GoParams, parse, repair_fen};
pub use session::{Event, Flow, Session, run};
