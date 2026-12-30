// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `lints` gate: the Rust shapes this repository does not write.
//!
//! Clippy and rustc refuse what a lint table names, and a lint table cannot name everything this repository means by strict: an `#[allow]` that outlives the code it excused, a glob that lets another module add a name to this scope, an error that is a `String`.
//! Each such shape is a kind, declared once in `kinds.rs` with the remedy a person reads when it is found, and listed in `docs/design/strictness.md`.
//! Each kind belongs to one family of rules, one file under `rules/`, which reads the syntax tree `syn` builds and reports every place the shape occurs.
//!
//! The gate reports every violation in the Rust sources that `universe.rs` finds.
//! The catalogue and fixtures must agree with the rules in `kinds.rs`.
//! Pass `--list` to print each finding on standard output as well as the diagnostic on standard error.

mod catalogue;
mod kinds;
mod rules;
mod universe;

use std::collections::BTreeSet;
use std::fmt;
use std::io;
use std::path::Path;

pub use self::catalogue::{document_violations, fixture_path, fixture_violations};
pub use self::kinds::{Family, Kind, Status};
pub(crate) use self::rules::has_redirect_or_opaque_macro;
use crate::shared::{self, Gate};
use crate::syntax;

/// The `lints` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: "lints",
    purpose: concat!(
        "check Cargo sources, unfinished code in the core crate, and all enforced rules in ",
        "docs/design/strictness.md and xtask/tests/lints/"
    ),
    reference: "docs/design/strictness.md",
    run,
};

/// One Rust file the gate reads.
#[derive(Debug)]
pub struct Source {
    /// Where it is, as a repository path with forward slashes.
    pub path: String,
    /// What it holds.
    pub text: String,
    /// Its syntax tree.
    pub syntax: syn::File,
}

impl Source {
    /// Parse `text` as the whole of the Rust file at `path`.
    ///
    /// # Errors
    ///
    /// The error `syn` reports when `text` is not a Rust file.
    pub fn parse(path: &str, text: String) -> syn::Result<Self> {
        let syntax = syntax::parse_file(&text)?;
        Ok(Self {
            path: path.to_owned(),
            text,
            syntax,
        })
    }
}

/// What every rule family is handed: the repository, and every Rust file the gate reads in it.
#[derive(Debug, Clone, Copy)]
pub struct Tree<'a> {
    /// The repository root, for a rule that reads a data file beside the sources.
    pub root: &'a Path,
    /// Every Rust file, in path order.
    pub sources: &'a [Source],
}

/// One shape found in one file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    /// The file, as a repository path.
    pub file: String,
    /// The line the shape starts on, counted from one.
    pub line: usize,
    /// What was found.
    pub kind: Kind,
    /// The shape as written, or what about it is refused.
    pub message: String,
}

impl Finding {
    /// A finding of `kind` in `source`, on the line `span` starts on.
    #[must_use]
    pub fn at(source: &Source, span: proc_macro2::Span, kind: Kind, message: String) -> Self {
        Self {
            file: source.path.clone(),
            line: span.start().line,
            kind,
            message,
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{file}:{line}: {kind}: {message}",
            file = self.file,
            line = self.line,
            kind = self.kind,
            message = self.message
        )
    }
}

/// What the families reported over a tree.
#[derive(Debug, Default)]
pub struct Scan {
    /// Every finding of an enforced kind, reported by the family that owns it, in file and line order.
    pub findings: Vec<Finding>,
    /// Every report a family was not entitled to make: a kind `kinds.rs` gives another family, or one of its own it does not list as enforced.
    pub refusals: Vec<String>,
}

/// Run every family over `tree`.
///
/// # Errors
///
/// A family could not read a file beside the sources.
pub fn scan(tree: &Tree<'_>) -> io::Result<Scan> {
    let mut scan = Scan::default();
    for family in Family::ALL {
        for finding in rules::check(*family, tree)? {
            let owner = finding.kind.family();
            if owner != *family {
                scan.refusals.push(format!(
                    "{finding}: reported by {reporter}, and `{kind}` belongs to {owner}",
                    reporter = family.file(),
                    kind = finding.kind,
                    owner = owner.file()
                ));
            } else if finding.kind.status() == Status::Pending {
                scan.refusals.push(format!(
                    "{finding}: `{kind}` is pending, and {reporter} reported it; list it in that \
                     file's `ENFORCED`",
                    kind = finding.kind,
                    reporter = family.file()
                ));
            } else {
                scan.findings.push(finding);
            }
        }
    }
    scan.findings.sort();
    scan.findings.dedup();
    Ok(scan)
}

/// Run every family over `text`, read as the one Rust file at `path` of the repository at `root`.
///
/// # Errors
///
/// `text` is not a Rust file, or a family could not read a file beside the sources.
pub fn scan_source(root: &Path, path: &str, text: &str) -> io::Result<Scan> {
    let source = Source::parse(path, text.to_owned())
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, format!("{path}: {error}")))?;
    scan(&Tree {
        root,
        sources: &[source],
    })
}

/// `path` as it is written, its segments joined by `::`.
fn path_text(path: &syn::Path) -> String {
    let segments: Vec<String> = path
        .segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect();
    let joined = segments.join("::");
    if path.leading_colon.is_some() {
        format!("::{joined}")
    } else {
        joined
    }
}

/// What the gate was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    /// Check the sources.
    Check,
    /// Print each finding before reporting errors.
    List,
}

impl Request {
    /// Read the arguments that follow the gate's name.
    fn read(arguments: &[String]) -> io::Result<Self> {
        let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
        match words.as_slice() {
            [] => Ok(Self::Check),
            ["--list"] => Ok(Self::List),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "lints: expected no arguments or `--list`, received `{}`",
                    words.join(" ")
                ),
            )),
        }
    }
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let request = Request::read(arguments)?;
    let mut violations = crate::placeholder::check()?;
    violations.extend(execute(&shared::workspace_root()?, request)?);
    Ok(violations)
}

/// Every kind whose rule runs today.
fn enforced() -> BTreeSet<Kind> {
    Kind::ALL
        .iter()
        .copied()
        .filter(|kind| kind.status() == Status::Enforced)
        .collect()
}

/// Do what `request` asks of the repository at `root`.
fn execute(root: &Path, request: Request) -> io::Result<Vec<String>> {
    let universe = universe::read(root)?;
    let tree = Tree {
        root,
        sources: &universe.sources,
    };
    let scanned = scan(&tree)?;
    if request == Request::List {
        for finding in &scanned.findings {
            println!("{finding}");
        }
    }
    let mut violations = universe.violations;
    violations.extend(scanned.refusals);
    let enforced = enforced();
    violations.extend(catalogue::violations(root)?);
    for finding in &scanned.findings {
        violations.push(format!("{finding}. {}", finding.kind.remedy()));
    }
    println!(
        "lints: read {files} Rust file(s); {found} finding(s) of the {enforced} enforced \
             kind(s) out of {all}",
        files = universe.sources.len(),
        found = scanned.findings.len(),
        enforced = enforced.len(),
        all = Kind::ALL.len()
    );
    Ok(violations)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{Finding, Kind, Request, execute, path_text, scan_source};
    use crate::process;
    use crate::write::Scratch;

    #[track_caller]
    fn clippy_fixture(package: &str, source: &str) -> Scratch {
        let caller = std::panic::Location::caller();
        let label = format!("clippy-policy-{}-{}", caller.line(), caller.column());
        Scratch::new(&label, &[("Cargo.toml", package), ("src/lib.rs", source)])
            .expect("Clippy fixture")
    }

    #[track_caller]
    fn check_clippy(source: &str, diagnostic: Option<&str>) {
        let root = crate::shared::workspace_root().expect("workspace root");
        for (manifest, scope) in [("Cargo.toml", "workspace."), ("fuzz/Cargo.toml", "")] {
            let text = fs::read_to_string(root.join(manifest)).expect("workspace lint table");
            let (_, tail) = text
                .split_once(&format!("[{scope}lints.clippy]"))
                .expect("Clippy settings");
            let (table, _) = tail
                .split_once(&format!("[{scope}lints.rust]"))
                .expect("Rust settings");
            let package = format!(
                "[workspace]\n[package]\nname = \"lint-check\"\nversion = \"0.0.0\"\n\
                 edition = \"2024\"\npublish = false\n[lints.clippy]{table}"
            );
            let fixture = clippy_fixture(&package, source);
            let result = process::cargo(
                fixture.path(),
                &[
                    "clippy",
                    "--quiet",
                    "--offline",
                    "--tests",
                    "--color",
                    "never",
                    "--",
                    "-D",
                    "warnings",
                ]
                .map(std::ffi::OsStr::new),
                &[
                    (
                        "CARGO_TARGET_DIR",
                        fixture.path().join("target").as_os_str(),
                    ),
                    ("CLIPPY_CONF_DIR", root.as_os_str()),
                ],
            )
            .expect("Clippy runs");
            let output = result.stderr_text().expect("Clippy diagnostics");
            assert_eq!(
                result.succeeded(),
                diagnostic.is_none(),
                "{manifest}: {output}"
            );
            if let Some(message) = diagnostic {
                assert!(output.contains(message), "{manifest}: {output}");
            }
        }
    }

    #[test]
    fn overlapping_clippy_fixtures_keep_separate_sources() {
        let first = clippy_fixture("[workspace]", "fn first() {}");
        let path = first.path().join("src/lib.rs");
        {
            let second = clippy_fixture("[workspace]", "fn second() {}");
            assert_ne!(first.path(), second.path());
            assert_eq!(
                fs::read_to_string(&path).expect("first source"),
                "fn first() {}"
            );
        }
        assert_eq!(
            fs::read_to_string(path).expect("surviving source"),
            "fn first() {}"
        );
    }

    #[test]
    fn a_checked_lookup_passes_both_clippy_configurations() {
        check_clippy(
            "#[must_use] pub fn at(data: &[u8], n: usize) -> Option<u8> { data.get(n).copied() }",
            None,
        );
    }

    #[test]
    fn a_dynamic_index_in_production_is_rejected() {
        check_clippy(
            "#[must_use] pub const fn at(data: &[u8], n: usize) -> u8 { data[n] }",
            Some("indexing may panic"),
        );
    }

    #[test]
    fn a_slice_with_a_dynamic_bound_in_production_is_rejected() {
        check_clippy(
            "#[must_use] pub fn tail(data: &[u8], n: usize) -> &[u8] { &data[n..] }",
            Some("slicing may panic"),
        );
    }

    #[test]
    fn tests_can_index_a_slice() {
        check_clippy(
            "#[test] fn at() { let data: &[u8] = &[0]; let n = std::hint::black_box(0); assert_eq!(data[n], 0); }",
            None,
        );
    }

    #[test]
    fn lint_allowances_are_rejected() {
        check_clippy(
            "#[allow(dead_code)] fn unused() {}",
            Some("#[allow] attribute found"),
        );
    }

    #[test]
    fn a_lint_expectation_needs_a_reason() {
        check_clippy(
            "#[expect(clippy::unwrap_used)] pub fn read(x: Option<u8>) -> u8 { x.unwrap() }",
            Some("`expect` attribute without specifying a reason"),
        );
    }

    #[test]
    fn panicking_if_a_value_is_missing_is_rejected() {
        check_clippy(
            "#[must_use] pub fn read(data: Option<u8>) -> u8 { data.unwrap() }",
            Some("used `unwrap()`"),
        );
    }

    #[test]
    fn an_unwritten_body_is_rejected() {
        check_clippy(
            "pub fn run() { todo!() }",
            Some("`todo` should not be present"),
        );
    }

    #[test]
    fn a_stale_expectation_fails_when_warnings_are_errors() {
        check_clippy(
            "#[expect(clippy::unwrap_used, reason = \"the source is nonempty\")] pub fn visit() {}",
            Some("lint expectation is unfulfilled"),
        );
    }

    #[test]
    fn a_justified_and_fulfilled_expectation_is_accepted() {
        check_clippy(
            "#[expect(clippy::unwrap_used, reason = \"the sole caller passes Some(0)\")] const fn value(input: Option<u8>) -> u8 { input.unwrap() } #[test] fn read() { assert_eq!(value(Some(0)), 0); }",
            None,
        );
    }

    #[test]
    fn lint_expectations_cannot_hide_an_unchecked_index() {
        check_clippy(
            "#[must_use] #[expect(clippy::indexing_slicing, reason = \"caller checks the length\")] \
             pub const fn at(data: &[u8], n: usize) -> u8 { data[n] }",
            Some("E0453"),
        );
    }

    #[test]
    fn a_conditional_lint_level_cannot_hide_a_slice() {
        check_clippy(
            "#[cfg_attr(test, expect(clippy::indexing_slicing, reason=\"length checked\"))] pub fn tail(bytes: &[u8], n: usize) -> &[u8] { &bytes[n..] }",
            Some("E0453"),
        );
    }

    #[test]
    fn each_glob_keeps_its_own_location() {
        let source = "use std::io::*;\n\nuse std::fs::*;\n";
        let scan = scan_source(Path::new("."), "k/src/lib.rs", source).expect("scan");
        let positions: Vec<_> = scan
            .findings
            .iter()
            .filter(|finding| finding.kind == Kind::GlobImport)
            .map(|finding| (finding.file.as_str(), finding.line))
            .collect();
        assert_eq!(positions, [("k/src/lib.rs", 1), ("k/src/lib.rs", 3)]);
        assert_eq!(scan.refusals, Vec::<String>::new());
    }

    #[test]
    fn an_allowance_does_not_hide_a_glob() {
        let source = "#![allow(dead_code)]\nuse std::io::*;\n";
        let scan = scan_source(Path::new("."), "k/src/lib.rs", source).expect("scan");
        let hits: Vec<_> = scan
            .findings
            .iter()
            .map(|hit| (hit.line, hit.kind))
            .collect();
        assert_eq!(hits, [(1, Kind::AllowAttribute), (2, Kind::GlobImport)]);
    }

    #[test]
    fn distinct_imports_on_the_same_line_keep_both_messages() {
        let scan = scan_source(
            Path::new("."),
            "k/src/lib.rs",
            "use std::fs::*; use std::io::*;",
        )
        .expect("scan");
        let messages: Vec<_> = scan.findings.iter().map(ToString::to_string).collect();
        assert_eq!(
            messages,
            [
                "k/src/lib.rs:1: glob-import: `use std::fs::*`",
                "k/src/lib.rs:1: glob-import: `use std::io::*`"
            ]
        );
    }

    #[test]
    fn a_prelude_does_not_hide_an_unrelated_import() {
        let scan = scan_source(
            Path::new("."),
            "k/src/lib.rs",
            "use std::io::prelude::*;\nuse std::io::*;",
        )
        .expect("scan");
        assert_eq!(scan.findings.len(), 1);
        let hit = scan.findings.first().expect("ordinary glob");
        assert_eq!((hit.kind, hit.line), (Kind::GlobImport, 2));
    }

    fn words(arguments: &[&str]) -> Vec<String> {
        arguments.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn the_arguments_ask_for_one_thing_and_anything_else_is_an_error() {
        assert_eq!(Request::read(&[]).expect("read"), Request::Check);
        assert_eq!(
            Request::read(&words(&["--list"])).expect("read"),
            Request::List
        );
        Request::read(&words(&["--bless"])).unwrap_err();
        Request::read(&words(&["--introduce", "glob-import"])).unwrap_err();
        Request::read(&words(&["--introduce", "nothing"])).unwrap_err();
        Request::read(&words(&["--introduce"])).unwrap_err();
        Request::read(&words(&["--bless", "--list"])).unwrap_err();
    }

    #[test]
    fn a_finding_is_read_as_a_place_a_kind_and_what_was_written() {
        let finding = Finding {
            file: "a/b.rs".to_owned(),
            line: 7,
            kind: Kind::GlobImport,
            message: "`use super::*`".to_owned(),
        };
        assert_eq!(finding.to_string(), "a/b.rs:7: glob-import: `use super::*`");
    }

    #[test]
    fn a_path_is_written_the_way_the_source_spells_it() {
        {
            let path: syn::Path = syn::parse_str("::core::fmt::Debug").expect("a path");
            assert_eq!(path_text(&path), "::core::fmt::Debug");
        }
        {
            let path: syn::Path = syn::parse_str("clippy::unwrap_used").expect("a path");
            assert_eq!(path_text(&path), "clippy::unwrap_used");
        }
    }

    #[test]
    fn a_source_that_does_not_parse_is_an_error_naming_it() {
        let error = scan_source(Path::new("."), "x.rs", "fn (").expect_err("refused");
        assert!(error.to_string().starts_with("x.rs: "), "{error}");
    }

    fn repository(label: &str, ledger: &str, ceiling: &str) -> Scratch {
        sources(
            label,
            &[
                ("docs/strictness/lints.toml", ledger),
                ("xtask/ceilings/lints.txt", ceiling),
            ],
        )
    }

    fn sources(label: &str, records: &[(&str, &str)]) -> Scratch {
        let mut files = vec![
            ("k/Cargo.toml", "[package]\nname = \"k\"\n"),
            (
                "k/src/lib.rs",
                "#![allow(dead_code)]\nmod a;\nuse std::io::*;\nuse std::io::prelude::*;\n",
            ),
            ("k/src/a.rs", "use super::*;\n"),
        ];
        files.extend_from_slice(records);
        let scratch = Scratch::new(label, &files).expect("a scratch directory");
        let initialized = process::git(scratch.path(), &["init", "--quiet"]).expect("git runs");
        assert!(
            initialized.succeeded(),
            "{}",
            initialized.stderr_text().expect("git writes UTF-8")
        );
        scratch
    }

    #[test]
    fn checking_a_crate_needs_no_exception_files() {
        let scratch = sources("lints-sources", &[]);
        for arguments in [words(&[]), words(&["--list"])] {
            let mode = Request::read(&arguments).expect("a source check");
            let result = execute(scratch.path(), mode);
            assert!(result.is_ok());
            let messages = result.expect("the sources are readable");
            assert!(
                messages
                    .iter()
                    .any(|line| line.starts_with("k/src/a.rs:1: glob-import:"))
            );
        }
    }

    fn read(scratch: &Scratch, path: &str) -> String {
        fs::read_to_string(scratch.path().join(path)).expect("readable")
    }

    #[test]
    fn an_exception_record_cannot_hide_an_enforced_finding() {
        let scratch = repository(
            "lints-check",
            "# Debt.\n\n[allow-attribute]\n\"k/src/lib.rs\" = 1\n\n[glob-import]\n\"k/src/a.rs\" = 1\n",
            "# Ceiling.\n2\n",
        );
        let violations = execute(scratch.path(), Request::List).expect("the gate runs");
        let text = violations.join("\n");
        assert!(
            text.contains("k/src/lib.rs:3: glob-import: `use std::io::*`"),
            "{text}"
        );
        assert!(text.contains("k/src/a.rs:1: glob-import: `use super::*`"));
        assert!(!text.contains("io::prelude"), "{text}");
        assert!(text.contains("k/src/lib.rs:1: allow-attribute:"), "{text}");
        assert!(text.contains("docs/design/strictness.md"), "{text}");
    }

    #[test]
    fn source_checks_leave_existing_files_intact() {
        let scratch = repository("lints-scan", "[glob-import]\n", "0\n");
        let violations = execute(scratch.path(), Request::Check).expect("the gate runs");
        assert!(
            violations
                .iter()
                .any(|message| message.contains("k/src/lib.rs:3: glob-import:"))
        );
        assert_eq!(
            read(&scratch, "docs/strictness/lints.toml"),
            "[glob-import]\n"
        );
        assert_eq!(read(&scratch, "xtask/ceilings/lints.txt"), "0\n");
    }
}
