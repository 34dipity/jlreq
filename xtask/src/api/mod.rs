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

#[cfg(test)]
mod tests {
    use super::{Sources, contract, surface};
    use crate::{process, write};
    use std::{ffi::OsStr, fs};

    /// Both libraries, one of which keeps a `src/lib.rs` that Cargo ignores, under a contract of one item.
    const WORKSPACE: [(&str, &str); 7] = [
        (
            "Cargo.toml",
            "[workspace]\nmembers=['crates/jlreq','crates/jlreq-core']\nresolver='3'\n",
        ),
        (
            "crates/jlreq/Cargo.toml",
            "[package]\nname='jlreq'\nversion='0.1.0'\nedition='2024'\n[lib]\npath='src/actual.rs'\n[dependencies]\njlreq-core={path='../jlreq-core'}\n",
        ),
        ("crates/jlreq/src/lib.rs", "pub struct Unused;\n"),
        ("crates/jlreq/src/actual.rs", "pub struct Existing;\n"),
        (
            "crates/jlreq-core/Cargo.toml",
            "[package]\nname='jlreq-core'\nversion='0.1.0'\nedition='2024'\n",
        ),
        ("crates/jlreq-core/src/lib.rs", "pub struct Core;\n"),
        (
            contract::FILE,
            "[[module]]\npath = \"jlreq\"\nitems = [\"Existing\"]\n",
        ),
    ];

    struct Workspace(write::Scratch);

    impl Workspace {
        /// The workspace with these files in place of its own, which Cargo builds.
        fn new(label: &str, files: &[(&str, &str)]) -> Self {
            let workspace = Self(write::Scratch::new(label, &WORKSPACE).expect("a workspace"));
            for (path, text) in files {
                workspace.write(path, text);
            }
            let arguments = ["check", "--workspace", "--offline"].map(OsStr::new);
            let built = process::cargo(workspace.0.path(), &arguments, &[]).expect("Cargo runs");
            assert!(built.succeeded(), "{:?}", built.stderr_text());
            workspace
        }

        fn write(&self, path: &str, text: &str) {
            write::file(&self.0.path().join(path), text.as_bytes()).expect("a written file");
        }

        fn surface(&self) -> Vec<String> {
            let root = self.0.path();
            let contract = fs::read_to_string(root.join(contract::FILE)).expect("a contract");
            let mut sources = Sources::read(root).expect("both libraries");
            surface(root, &contract, &mut sources).expect("both surfaces")
        }
    }

    #[test]
    fn a_listed_name_does_not_hide_its_untested_members() {
        let source = "pub enum Existing { Nearest, Both }\nimpl Existing {\n    pub fn units(&self) -> u8 { self.local() }\n    fn local(&self) -> u8 { 0 }\n}\n";
        let workspace = Workspace::new("api-members", &[("crates/jlreq/src/actual.rs", source)]);
        assert_eq!(
            workspace.surface(),
            ["Both", "Nearest", "units"]
                .map(|member| format!("untested operation jlreq::Existing::{member}"))
        );
    }

    #[test]
    fn an_alias_and_a_core_export_carry_the_members_of_their_target() {
        let workspace = Workspace::new(
            "api-aliases",
            &[
                (
                    "crates/jlreq-core/src/lib.rs",
                    "pub enum Choice { Start, End }\n",
                ),
                (
                    "crates/jlreq/src/actual.rs",
                    "mod detail;\npub use jlreq_core::{Choice};\npub type Existing = detail::Value;\n",
                ),
                (
                    "crates/jlreq/src/detail.rs",
                    "pub struct Value;\nimpl Value { pub fn get(self) -> u8 { 1 } }\n",
                ),
                (
                    contract::FILE,
                    "[[module]]\npath = \"jlreq\"\nitems = [\"Existing\", \"Choice\"]\n",
                ),
            ],
        );
        assert_eq!(
            workspace.surface(),
            ["Choice::End", "Choice::Start", "Existing::get"]
                .map(|member| format!("untested operation jlreq::{member}"))
        );
    }
}
