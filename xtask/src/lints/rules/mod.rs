// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The rule families, and the one place that calls them.
//!
//! Every family is one file, and every file implements [`Check`] on a unit struct named `Rules`: the kinds it enforces, and the check that finds them.
//! The trait is the whole interface, so every family is called the same way and a family is filled in without touching a file another family shares.
//! What a family may report is held by the dispatcher in `lints/mod.rs`: only kinds `kinds.rs` gives it, and only those it lists as enforced.

mod attributes;
mod defaults;
mod jlreq;
mod results;
mod types;

use std::io;

pub(crate) use self::attributes::has_redirect_or_opaque_macro;
use super::{Family, Finding, Kind, Tree};

/// What every family is: the kinds it enforces, and the check that finds them.
pub(super) trait Check {
    /// The kinds of this family the gate enforces; each is one `kinds.rs` gives this family, and every other kind of it is pending.
    const ENFORCED: &'static [Kind];

    /// Every finding of this family's enforced kinds in `tree`.
    ///
    /// # Errors
    ///
    /// A file beside the sources that the family reads could not be read.
    fn check(tree: &Tree<'_>) -> io::Result<Vec<Finding>>;
}

/// The kinds `family` enforces.
pub(super) const fn enforced(family: Family) -> &'static [Kind] {
    match family {
        Family::Attributes => attributes::Rules::ENFORCED,
        Family::Types => types::Rules::ENFORCED,
        Family::Results => results::Rules::ENFORCED,
        Family::Defaults => defaults::Rules::ENFORCED,
        Family::Jlreq => jlreq::Rules::ENFORCED,
    }
}

/// Every finding `family` reports over `tree`.
pub(super) fn check(family: Family, tree: &Tree<'_>) -> io::Result<Vec<Finding>> {
    match family {
        Family::Attributes => attributes::Rules::check(tree),
        Family::Types => types::Rules::check(tree),
        Family::Results => results::Rules::check(tree),
        Family::Defaults => defaults::Rules::check(tree),
        Family::Jlreq => jlreq::Rules::check(tree),
    }
}
