// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The composition pipeline, one private module per stage.
//!
//! Each stage names what it takes from the others, so a stage's reach is read from its imports rather than from one shared scope.
//! Only [`Composer`] leaves the pipeline.

mod adjustment;
mod composition;
mod cost;
mod distribution;
mod jidori;
mod placement;
mod ruby;
mod search;
mod special;
#[cfg(test)]
mod tests;
#[cfg(any(kani, all(test, jlreq_lean_vectors)))]
mod vector_input;

pub use composition::Composer;
