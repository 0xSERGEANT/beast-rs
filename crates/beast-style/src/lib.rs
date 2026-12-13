//! Layer 5 of the beast-rs engine: playing style and aggression (design doc, section 10).
//!
//! A [`StyleProfile`] holds the six parameters of a style. It gives two things to the layers
//! below, which know nothing of aggression: the weights of the evaluation,
//! [`StyleProfile::eval_params`], and a [`StylePolicy`], the [`SearchPolicy`] of the search.
//! [`StyleProfile::NEUTRAL`] is the classical engine and [`StyleProfile::at_level`] moves from it
//! toward [`StyleProfile::MAX`] on one axis; [`StyleProfile::only`] turns one parameter on, for
//! ablation.
//!
//! [`SearchPolicy`]: beast_search::SearchPolicy

#![warn(clippy::missing_docs_in_private_items)]

mod policy;
mod profile;

pub use policy::StylePolicy;
pub use profile::{Component, ProfileError, StyleProfile};
