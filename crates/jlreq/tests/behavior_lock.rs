// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The behavior lock: one digest per named item of a fixed corpus, held to `tests/behavior.lock`.
//!
//! The goldens beside this file hold what a handful of scenarios reasoned, and `workload.txt` holds what they cost.
//! Neither holds the answer itself: a change that moves one glyph by one 26.6 unit, reorders two diagnostics, or makes a caret query land one byte later passes both.
//! This test records everything the library answers for a fixed corpus of inputs the repository already keeps, and reduces each answer to a SHA-256 digest, so that a refactoring can prove it changed nothing observable by leaving every line of the lock where it was.
//!
//! The corpus is every trace scenario of `tests/document_trace.rs` and of `jlreq-core`'s `tests/trace_goldens.rs`, the shapes of `tests/workload.rs`, the inputs of every example in both crates but `system_fonts` (whose input is whatever fonts the host has installed), and every seed under `fuzz/seeds/` for the composition, high-level layout, region flow and replay-bundle harnesses.
//! For each it records the layout or the refusal, every diagnostic, the decision trace where one is taken, and what the editing queries answer over the source.
//! The conformance crate locks the published suite separately because only it may read JSON.
//! No other corpus is locked, in either half: not the seeds of the input-validation, protocol-parser and `name`-table harnesses, and not the geometry and construct corpora, which `just verify` witnesses through their own tests.
//!
//! An item is a function of the corpus and the code alone, so its digest is the same on every platform, in debug and in release, and on every run.
//! To adopt an intended change, run with `JLREQ_BLESS=1`, read which items moved, and say in the commit message why they did.
//! An item that moved without a reason is the finding, not the noise.
//!
//! A packaged copy of this crate carries no fuzz seeds, since they live above the crate's own root.
//! Run from one, the test says so and holds only the items it could compute; the repository's own run is the one that holds them all.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::Path;

mod behavior_support;
mod options_support;

use behavior_support::{bytes, facade, lock, scenarios, seeds};
use lock::Record;

#[derive(Debug)]
pub(crate) enum BehaviorError {
    Io(io::Error),
    Layout(jlreq::LayoutError),
    Input(jlreq::core::InputError),
    Compose(jlreq::core::ComposeError),
    Lock(lock::LockError),
    DuplicateItem,
    Violation(String),
}

impl From<io::Error> for BehaviorError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<jlreq::LayoutError> for BehaviorError {
    fn from(error: jlreq::LayoutError) -> Self {
        Self::Layout(error)
    }
}

impl From<jlreq::core::InputError> for BehaviorError {
    fn from(error: jlreq::core::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<jlreq::core::ComposeError> for BehaviorError {
    fn from(error: jlreq::core::ComposeError) -> Self {
        Self::Compose(error)
    }
}

impl From<lock::LockError> for BehaviorError {
    fn from(error: lock::LockError) -> Self {
        Self::Lock(error)
    }
}

impl From<String> for BehaviorError {
    fn from(error: String) -> Self {
        Self::Violation(error)
    }
}

impl From<&str> for BehaviorError {
    fn from(error: &str) -> Self {
        Self::Violation(error.to_owned())
    }
}

impl fmt::Display for BehaviorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Layout(error) => error.fmt(formatter),
            Self::Input(error) => error.fmt(formatter),
            Self::Compose(error) => error.fmt(formatter),
            Self::Lock(error) => error.fmt(formatter),
            Self::DuplicateItem => formatter.write_str("the corpus names one item twice"),
            Self::Violation(error) => formatter.write_str(error),
        }
    }
}

impl std::error::Error for BehaviorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Layout(error) => Some(error),
            Self::Input(error) => Some(error),
            Self::Compose(error) => Some(error),
            Self::Lock(error) => Some(error),
            Self::DuplicateItem | Self::Violation(_) => None,
        }
    }
}

/// Where the lock lives, relative to this crate.
const LOCK: &str = "tests/behavior.lock";

/// The items only the repository can compute, by the prefix their names share.
const REPOSITORY_ONLY: &str = "seed/";

/// Every item of the corpus, by name, as its digest.
#[derive(Debug, Default)]
pub(crate) struct Corpus {
    /// The digest of every item recorded so far.
    digests: BTreeMap<String, String>,
}

impl Corpus {
    /// Record one item, refusing a name the corpus has already used.
    pub(crate) fn item(&mut self, name: String, record: Record) -> Result<(), BehaviorError> {
        let digest = record.digest();
        match self.digests.insert(name, digest) {
            None => Ok(()),
            Some(_) => Err(BehaviorError::DuplicateItem),
        }
    }
}

/// This crate's own directory.
fn manifest() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Whether this is a packaged copy rather than the repository.
///
/// Cargo writes `Cargo.toml.orig` into every crate it packages and nowhere else, so its presence says exactly that the repository around the crate is gone.
fn packaged() -> bool {
    std::fs::metadata(manifest().join("Cargo.toml.orig")).is_ok_and(|metadata| metadata.is_file())
}

/// Every item this run can compute.
fn corpus() -> Result<Corpus, BehaviorError> {
    let mut corpus = Corpus::default();
    scenarios::collect(&mut corpus)?;
    if !packaged() {
        seeds::collect(&mut corpus, &manifest().join("../../fuzz"))?;
    }
    Ok(corpus)
}

/// Everything the library answers for the corpus is what it answered when the lock was last blessed.
#[test]
fn every_locked_item_answers_as_it_did() -> Result<(), BehaviorError> {
    let corpus = corpus()?;
    let unexamined: &[&str] = if packaged() { &[REPOSITORY_ONLY] } else { &[] };
    match lock::hold(&manifest().join(LOCK), &corpus.digests, unexamined) {
        Ok(summary) => {
            println!("behavior lock (facade half): {summary}");
            Ok(())
        },
        Err(report) => Err(report.into()),
    }
}
