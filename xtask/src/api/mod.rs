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

impl Direction {
    unit_variants!(const BOTH: 2 = [Writes, Reads]);

    /// The public method on this side, and the text that opens its declaration.
    const fn method(self) -> (&'static str, &'static str) {
        match self {
            Self::Writes => ("Style::answers", "fn answers(&self)"),
            Self::Reads => ("StyleBuilder::answer", "fn answer(mut self,"),
        }
    }
}

/// Expand the helper calls of the published answers, first for the writer and then for the reader.
#[must_use]
pub fn expand_style_answer_helpers(source: &str) -> [String; 2] {
    Direction::BOTH.map(|direction| answers::expand(source, direction))
}

#[cfg(test)]
mod tests {
    use super::{Sources, contract, decisions, policy, surface};
    use crate::{process, write};
    use std::{ffi::OsStr, fs, io, path::Path};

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

    type Check = fn(&Path, &str, &mut Sources) -> io::Result<Vec<String>>;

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

        fn report(&self, check: Check) -> Vec<String> {
            let root = self.0.path();
            let contract = fs::read_to_string(root.join(contract::FILE)).expect("a contract");
            let mut sources = Sources::read(root).expect("both libraries");
            check(root, &contract, &mut sources).expect("a report")
        }
    }

    #[test]
    fn the_gate_takes_no_arguments() {
        super::run(&["--bless".to_owned()]).unwrap_err();
    }

    #[test]
    fn the_gate_holds_over_this_repository() {
        let problems = super::run(&[]).unwrap();
        let repeated = problems
            .iter()
            .filter(|problem| problem.contains("second name"));
        assert_eq!(repeated.count(), 0);
    }

    #[test]
    fn each_side_names_a_method_of_the_style_module() {
        let style = include_str!("../../../crates/jlreq-core/src/style.rs");
        for direction in super::Direction::BOTH {
            let (_, signature) = direction.method();
            assert_eq!(style.matches(signature).count(), 1, "{signature}");
        }
    }

    #[test]
    fn a_row_links_each_item_to_a_test_that_observes_it() {
        let table = "docs/design/public-operations.tsv";
        let grid = "#[test] fn grid() { assert_eq!(jlreq::width(), jlreq::EM); }\n";
        let workspace = Workspace::new(
            "api-items",
            &[
                (
                    "crates/jlreq/src/actual.rs",
                    "pub struct Existing;\npub const EM: u8 = 8;\npub fn width() -> u8 { EM }\n",
                ),
                (
                    contract::FILE,
                    "[[module]]\npath = \"jlreq\"\nitems = [\"Existing\", \"EM\", \"width\"]\n",
                ),
                ("crates/jlreq/tests/contract.rs", grid),
                (
                    table,
                    "jlreq::EM jlreq::Unlisted\t-\tjlreq/contract#grid\njlreq::width\t-\tjlreq/contract#gird\njlreq::Existing\t-\n",
                ),
            ],
        );
        assert_eq!(
            workspace.report(surface),
            [
                "unknown or repeated operation jlreq::Unlisted",
                "no active check for jlreq::Unlisted in jlreq/contract#grid",
                "no active check for jlreq::width in jlreq/contract#gird",
                "invalid operation group: jlreq::Existing\t-",
                "untested operation jlreq::Existing",
            ]
        );
        workspace.write(table, "jlreq::EM jlreq::width\t-\tjlreq/contract#grid\n");
        workspace.write(
            contract::FILE,
            "[[module]]\npath = \"jlreq\"\nitems = [\"EM\", \"width\"]\n",
        );
        assert_eq!(
            workspace.report(surface),
            ["`jlreq::Existing` is public, but docs/public-api.toml doesn't list it"]
        );
    }

    #[test]
    fn decisions_come_from_the_files_that_cargo_builds() {
        let style = "pub enum Level { Loose, Strict }\npub struct Style(Level);\nimpl Style {\n    pub const fn answers(&self) -> [(&'static str, &'static str); 1] {\n        [(\"kinsoku.level\", match self.0 {\n            Level::Loose => \"loose\",\n            Level::Strict => \"strict\",\n        })]\n    }\n    pub fn answer(mut self, question: &str, answer: &str) -> Option<Self> {\n        match question {\n            \"kinsoku.level\" => self.0 = match answer {\n                \"loose\" => Level::Loose,\n                \"strict\" => Level::Strict,\n                _ => return None,\n            },\n            _ => return None,\n        }\n        Some(self)\n    }\n}\n";
        let sealed = "sealed = [\"jlreq_core::axis::Axis\"]\n";
        let choices = "[[module]]\npath = \"jlreq_core::style\"\nitems = [\"Level\", \"Style\"]\n[[style_choice]]\nquestion = \"kinsoku.level\"\ntype = \"Level\"\ncount = 2\n";
        let core = "crates/jlreq-core/src/lib.rs";
        let workspace = Workspace::new(
            "api-decisions",
            &[
                (
                    core,
                    "#[path = \"open.rs\"]\npub mod axis;\n#[path = \"renamed.rs\"]\npub mod style;\n",
                ),
                (
                    "crates/jlreq-core/src/axis.rs",
                    "mod private { pub trait Sealed {} }\npub trait Axis: private::Sealed {}\n",
                ),
                ("crates/jlreq-core/src/open.rs", "pub trait Axis {}\n"),
                ("crates/jlreq-core/src/style.rs", style),
                (
                    "crates/jlreq-core/src/renamed.rs",
                    &style.replace("strict", "stricter"),
                ),
                (contract::FILE, &format!("{sealed}{choices}")),
                (
                    policy::FILE,
                    concat!("question\tpermits\n", "kinsoku.level\tloose strict\n"),
                ),
            ],
        );
        let found = workspace.report(decisions);
        assert_eq!(found.len(), 3, "{found:#?}");
        assert!(found[0].contains("`jlreq_core::axis::Axis`"), "{found:#?}");
        assert!(found[1].contains("Style::answers") && found[1].contains("stricter"));
        assert!(found[2].contains("StyleBuilder::answer") && found[2].contains("stricter"));
        workspace.write(core, "pub mod axis;\npub mod style;\n");
        assert_eq!(workspace.report(decisions), [""; 0]);
        workspace.write(contract::FILE, choices);
        assert_eq!(
            workspace.report(decisions),
            ["docs/public-api.toml seals no trait"]
        );
    }

    #[test]
    fn a_listed_name_does_not_hide_its_untested_members() {
        let source = "pub enum Existing { Nearest, Both }\nimpl Existing {\n    pub fn units(&self) -> u8 { self.local() }\n    fn local(&self) -> u8 { 0 }\n}\n";
        let workspace = Workspace::new("api-members", &[("crates/jlreq/src/actual.rs", source)]);
        assert_eq!(
            workspace.report(surface),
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
            workspace.report(surface),
            ["Choice::End", "Choice::Start", "Existing::get"]
                .map(|member| format!("untested operation jlreq::{member}"))
        );
    }
}
