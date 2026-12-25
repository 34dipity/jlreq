// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Hold the public names of both libraries to `docs/public-api.toml`.
//!
//! The contract lists the names that each public module exports, the traits that no adopter can implement, and the enum that answers each question of the specification.
//! `docs/design/public-operations.tsv` links each item and member to a test that observes it.
//! The gate reads the module files that Cargo builds, so an unused copy of a file can't stand in for the real one.

use std::{fs, io, path::Path};

use self::source::{Sources, invalid};
use crate::shared::{self, Gate};

mod answers;
mod checks;
mod contract;
mod exports;
mod operations;
mod policy;
mod source;

/// The `api` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: "api",
    purpose: "jlreq and jlreq-core match docs/public-api.toml and all typed Style mappings exactly",
    reference: "docs/adr/0012-outcome-and-detail-compatibility.md and docs/design/api-spine.md",
    run,
};

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if let Some(first) = arguments.first() {
        return Err(invalid(format!(
            "the api gate takes no arguments; got `{first}`"
        )));
    }
    let root = shared::workspace_root()?;
    let contract = fs::read_to_string(root.join(contract::FILE))?;
    let mut sources = Sources::read(&root)?;
    let mut violations = surface(&root, &contract, &mut sources)?;
    violations.extend(decisions(&root, &contract, &mut sources)?);
    println!("api: checked both libraries against {}", contract::FILE);
    Ok(violations)
}

fn parsed(sources: &mut Sources, module: &str) -> io::Result<syn::File> {
    crate::syntax::parse_file(sources.module(module)?).map_err(io::Error::other)
}

/// Report each name that a module and the contract don't share, and each item that no test observes.
fn surface(root: &Path, contract: &str, sources: &mut Sources) -> io::Result<Vec<String>> {
    let modules = contract::modules(contract)?;
    let mut violations = Vec::new();
    for (path, items) in &modules {
        violations.extend(exports::compare(path, items, &parsed(sources, path)?));
    }
    violations.extend(operations::check(root, sources, &modules)?);
    Ok(violations)
}

/// Report each sealed trait that an adopter can implement, and each question that `Style` answers in other names.
fn decisions(root: &Path, contract: &str, sources: &mut Sources) -> io::Result<Vec<String>> {
    let sealed = contract::sealed(contract);
    let mut violations = Vec::new();
    if sealed.is_empty() {
        violations.push(format!("{} seals no trait", contract::FILE));
    }
    for path in &sealed {
        let module = path.rsplit_once("::").map_or("", |(module, _)| module);
        violations.extend(exports::unsealed(path, &parsed(sources, module)?));
    }
    let choices = contract::choices(contract)?;
    let questions = policy::questions(&fs::read_to_string(root.join(policy::FILE))?)?;
    let exported = contract::modules(contract)?.remove(policy::STYLE);
    let exported = exported.unwrap_or_default();
    violations.extend(policy::mapping(&choices, &questions, &exported));
    violations.extend(policy::names(sources.module(policy::STYLE)?, &questions));
    Ok(violations)
}

/// Which side of a match arm holds the name of an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    /// `Style::answers` names the answer in the value, `Variant => "name"`.
    Writes,
    /// `StyleBuilder::answer` names it in the pattern, `"name" => Variant`.
    Reads,
}

/// Expand the helper calls of the published answers, first for the writer and then for the reader.
#[must_use]
pub fn expand_style_answer_helpers(source: &str) -> [String; 2] {
    [Direction::Writes, Direction::Reads].map(|direction| answers::expand(source, direction))
}
