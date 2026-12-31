// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Repository maintenance tasks for the jlreq workspace.
//!
//! Run with `cargo run -p xtask -- <task>`, or through the `Justfile` recipes.
//!
//! Each task is one module exposing one `GATE`: the name it is invoked by, the sentence its holding justifies, the document to read when it does not hold, and the check itself.
//! [`GATES`] is the enumeration of every task and the whole routing decision, so a task is added by writing a module and one line in that table, and a task is filled in without touching a file any other task shares.
//!
//! The binary is argument parsing and dispatch and nothing else, and everything it dispatches to lives here, in a library, so that an integration test under `xtask/tests/` runs a gate through the same table the command line does.
//! Run with no task, it prints every gate and the sentence its holding justifies.
//! `ARCHITECTURE.md` describes what they enforce together, and the `design` recipe of the `Justfile` runs every one of them that reads nothing but the tree.
//! Every gate reports the exact census it examined, and no gate ever states that a check it could not run held.
//!
//! Two modules act on the machine rather than reading it: `write` owns every file the program writes, creates or removes, and `process` every process it starts.
//! [`syntax`] is the one that reads Rust for a lint, with `syn` and `proc-macro2`, the two dependencies `xtask` has, and its documentation names every other module that names either and says what for.

macro_rules! unit_variants {
    ($visibility:vis const $name:ident: $count:tt = [$first:ident $(, $rest:ident)* $(,)?]) => {
        #[doc = "All variants."]
        $visibility const $name: [Self; $count] = {
            match Self::$first {
                Self::$first $(| Self::$rest)* => {},
            }
            [Self::$first, $(Self::$rest),*]
        };
    };
}

mod api;
mod attest;
mod classes;
pub mod comments;
mod conform;
mod defects;
mod deferral;
mod deny;
mod dependency_versions;
mod derive;
mod direction;
mod engines;
mod examples;
mod facts;
mod generate;
mod haskell_proof;
mod inventory;
mod kani;
mod kani_container;
mod lean;
mod lean_canary;
pub mod lints;
mod miri;
mod mutation_catalog;
pub mod native_sum;
mod placeholder;
mod policy;
mod process;
mod purity;
mod reader_coverage;
#[cfg(test)]
mod reader_proof;
mod reference_tab_proof;
mod release;
mod repository;
mod rule_address;
mod shared;
mod smt;
mod spacing;
mod specification;
pub mod syntax;
mod terms;
mod test_series;
mod vocabulary;
pub mod workflow;
pub mod write;

pub use crate::shared::Gate;
pub use api::expand_style_answer_helpers;
pub use miri::TOOLCHAIN as MIRI_TOOLCHAIN;
pub use process::{clock, command, environment, nextest_leaks};
pub use test_series::test_commands;

/// Every task, in the order the usage message lists them.
pub const GATES: &[Gate] = &[
    purity::GATE,
    api::GATE,
    direction::GATE,
    derive::GATE,
    generate::GATE,
    dependency_versions::GATE,
    attest::GATE,
    conform::GATE,
    examples::GATE,
    deny::GATE,
    vocabulary::GATE,
    repository::GATE,
    release::semver::GATE,
    release::archives::GATE,
    release::notes::GATE,
    facts::GATE,
    engines::GATE,
    engines::commands::AVAILABLE,
    engines::suite::GATE,
    conform::census::ALL,
    conform::census::selected::GATE,
    conform::census::GATE,
    conform::census::IDS,
    kani::GATE,
    kani_container::GATE,
    lean::GATE,
    lean_canary::GATE,
    miri::GATE,
    mutation_catalog::GATE,
    reader_coverage::GATE,
    smt::GATE,
    test_series::GATE,
    native_sum::GATE,
    haskell_proof::GATE,
    reference_tab_proof::GATE,
    comments::GATE,
    lints::GATE,
];

/// The gate invoked by `name`, if [`GATES`] has one.
#[must_use]
pub fn gate(name: &str) -> Option<&'static Gate> {
    GATES.iter().find(|gate| gate.name == name)
}

/// How to invoke a task, followed by every gate and what its holding states, one per line.
#[must_use]
pub fn usage() -> String {
    let mut lines = vec![String::from("usage: cargo run -p xtask -- <task>")];
    lines.extend(GATES.iter().map(|gate| {
        format!(
            "  {name:<11}  {purpose}",
            name = gate.name,
            purpose = gate.purpose
        )
    }));
    lines.push(String::new());
    lines.join("\n")
}
