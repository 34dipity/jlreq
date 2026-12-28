// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `lean` gate: the theorem layer under `proofs/lean` is what `proofs/lean/THEOREMS.toml` says it is.
//!
//! The catalogue has one entry for each theorem the library exports, and the gate holds it to three readings of the package in both directions.
//!
//! - The audit's report, which `lake exe jlreq-audit` prints from the built library and `--audit` names: every theorem it lists is an entry and every entry is listed, each resting on no axiom but `propext`, `Classical.choice` and `Quot.sound`, at the type the entry freezes, and with the witness the entry names among the ones the audit found, whose proofs apply the theorem to an input.
//! - The sources, read word by word: every public theorem is an entry and every entry is declared, in the module it names, documented, under the statement the entry freezes, with its witness a private theorem beside it; and every module under `Jlreq/` is one the root imports, so no theorem sits in a file the build never reads.
//! - The Rust side: the function an entry names is declared under `crates/`, and the vectors it names are a file under `proofs/lean/vectors/` that a `lean_vectors.rs` test beside that function includes and runs.
//! - The model: the definition an entry names is a public `def` of the library, its frozen type names it, and the oracle names it where it computes the entry's vectors — from the file's name in `Oracle.lean` through every definition of the oracle the computation uses — so the vectors are the model's and not an expression that happens to agree with Rust.
//!   The reading is lexical, which is why `proofs/lean/README.md` counts the oracle as trusted code a review holds, as the audit is.
//!
//! The statement is frozen because a proof may change and what it proves may not: a weaker statement is a new entry, reviewed as one.
//! Its text is frozen and so is its type as the kernel holds it, because the same text means something else under another notation or instance, and the type the audit prints spells out every instance and uses no notation.
//! Every source is also held to the words the layer refuses — an unfinished proof, a proof that trusts compiled code, an axiom, code the kernel does not check, an option set outside `lakefile.toml`, syntax, a notation, an instance or an elaborator of its own, a `#` command, code run while elaborating — and the library to performing no input or output, which only the audit and the oracle may.
//! Both packages are held to the Lean release in [`TOOLCHAIN`], and each Lake file to its [`Form`]: the four options it sets, the build directory the recipes read, no other key but the few a package, its library and its executables need, and so no other package.
//! The canary's form differs from the proof package's only in letting a warning pass, which `sorry` needs.
//!
//! The gate builds nothing and runs no Lean: `just lean` builds the package, runs the audit into `target/lean/audit.tsv` and hands that file to this gate, which asks git for the tree and reads it.
//! `proofs/lean/README.md` says what the layer proves and what it trusts.

mod catalogue;
mod center;
pub(crate) mod clauses;
pub(crate) mod expansion;
mod occurrence;
mod page_grid;
mod rust;
mod search;
mod source;
mod wire;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use self::catalogue::{Audited, CATALOGUE, Entry, NONE};
use self::source::{Definition, Literal, Part, Reading, Theorem};
use crate::process;
use crate::shared::{self, Gate};

/// The `lean` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: "lean",
    purpose: concat!(
        "every theorem the Lean audit reports and every public theorem the sources under proofs/lean ",
        "declare is one entry of proofs/lean/THEOREMS.toml, documented, at the statement and the type ",
        "the entry freezes, with a witness that applies it, the model the oracle evaluates, its Rust function ",
        "and the vector test beside that function; no source holds a refused word; and both packages are ",
        "held to the pinned toolchain and options"
    ),
    reference: "proofs/lean/README.md",
    run,
};

/// The Lean release every proof here is a statement about, which each package's `lean-toolchain` names.
const TOOLCHAIN: &str = "leanprover/lean4:v4.34.1";

/// The proof package, from the repository root.
const PACKAGE: &str = "proofs/lean/";

/// The files that pin the toolchain: the proof package's and the canary's.
const TOOLCHAINS: [&str; 2] = [
    "proofs/lean/lean-toolchain",
    "proofs/lean-canary/lean-toolchain",
];

/// The library's root, which imports every module whose theorems are exported.
const ROOT: &str = "Jlreq";

/// Where the vectors are.
const VECTORS: &str = "proofs/lean/vectors/";

/// One Lake file the gate holds to an exact form, and the manifest Lake writes beside it.
#[derive(Debug, Clone, Copy)]
struct Form {
    /// The Lake file, from the repository root.
    lakefile: &'static str,
    /// The manifest beside it, which lists every package it requires.
    manifest: &'static str,
    /// Where the package builds, exactly as the Lake file writes it: beside Cargo's output, inside the one ignored directory.
    build: &'static str,
    /// Every option the package is elaborated under, each exactly as the Lake file writes it.
    options: [&'static str; 4],
}

/// The proof package, elaborated under every option the layer asks for, a warning an error among them.
const PROOFS: Form = Form {
    lakefile: "proofs/lean/lakefile.toml",
    manifest: "proofs/lean/lake-manifest.json",
    build: "buildDir = \"../../target/lean\"",
    options: [
        "autoImplicit = false",
        "relaxedAutoImplicit = false",
        "linter.missingDocs = true",
        "warningAsError = true",
    ],
};

/// The audit's canary, under the proof package's options but one: `sorry` is a warning, so its package alone lets a warning pass.
///
/// It builds where `just lean-selftest-gate` has the audit read it, so a Lake file that built it elsewhere would have the audit read what an earlier build left there.
const CANARY: Form = Form {
    lakefile: "proofs/lean-canary/lakefile.toml",
    manifest: "proofs/lean-canary/lake-manifest.json",
    build: "buildDir = \"../../target/lean-canary\"",
    options: [
        "autoImplicit = false",
        "relaxedAutoImplicit = false",
        "linter.missingDocs = true",
        "warningAsError = false",
    ],
};

/// Every Lake file of the repository, each in the one form the gate holds it to.
const FORMS: [Form; 2] = [PROOFS, CANARY];

/// What a manifest says when its package requires none.
const NO_PACKAGES: &str = "\"packages\": []";

/// The header of the one table a Lake file sets options in.
const OPTIONS_TABLE: &str = "[leanOptions]";

const AUDIT_EXECUTABLE: [&str; 4] = [
    "[[lean_exe]]",
    "name = \"jlreq-audit\"",
    "root = \"Audit\"",
    "supportInterpreter = true",
];

/// Every key a Lake file may set outside its options table, by the table it is set in: the package's own, which has no header, the library's, and each executable's.
///
/// Anything else is refused: a key such as `moreLeanArgs` or `weakLeanArgs` passes an option to Lean outside the options table, and `[[require]]` requires a package.
const LAKEFILE_KEYS: [(&str, &[&str]); 3] = [
    ("", &["name", "version", "defaultTargets", "buildDir"]),
    ("[[lean_lib]]", &["name"]),
    ("[[lean_exe]]", &["name", "root"]),
];

/// The derived tables whose first column is every specification address an entry may cite.
const SPEC_TABLES: [&str; 2] = ["spec/derived/rules.tsv", "spec/derived/anchors.tsv"];

/// Where the documents an entry may cite instead are.
const DOCUMENTS: &str = "docs/";

/// Check the package against the audit's report the arguments name: `--audit <file>`.
fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let [flag, report] = arguments else {
        return Err(usage());
    };
    if flag != "--audit" {
        return Err(usage());
    }
    let root = shared::workspace_root()?;
    let audit = fs::read_to_string(root.join(report)).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("{report}: {error}; `just lean` writes the audit's report there"),
        )
    })?;
    let tree = Tree::load(&root)?;
    let (census, findings) = check(&tree, report, &audit);
    println!("lean: {census}");
    Ok(findings)
}

pub(crate) fn check_layout_sources(root: &Path, findings: &mut Vec<String>) -> io::Result<()> {
    let tree = Tree::load(root)?;
    let entries = catalogue_entries(&tree, findings);
    findings.extend(Projection::findings(&tree, &entries, |projection| {
        matches!(projection, Projection::Search | Projection::Wire)
    }));
    Ok(())
}

/// How the gate is invoked, as the error it answers any other invocation with.
fn usage() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "lean takes `--audit <file>`, the report `lake exe jlreq-audit` printed, which `just lean` writes to target/lean/audit.tsv",
    )
}

/// The repository as the gate reads it.
#[derive(Debug, Default)]
struct Tree {
    /// Every path the repository holds.
    paths: BTreeSet<String>,
    /// The text of every file the gate reads, by path.
    texts: BTreeMap<String, String>,
    projections: center::Projections,
}

impl Tree {
    /// Read every file the gate reads out of the repository at `root`.
    fn load(root: &Path) -> io::Result<Self> {
        let mut tree = Self::default();
        for path in process::tracked_paths(root, &[])? {
            if read_by_the_gate(&path) {
                match fs::read_to_string(root.join(&path)) {
                    Ok(text) => {
                        tree.texts.insert(path.clone(), text);
                    },
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => {
                        return Err(io::Error::new(error.kind(), format!("{path}: {error}")));
                    },
                }
            }
            tree.paths.insert(path);
        }
        Ok(tree)
    }

    /// The text of the file at `path`, if the gate read one there.
    fn text(&self, path: &str) -> Option<&str> {
        self.texts.get(path).map(String::as_str)
    }
}

/// Whether the gate reads the text of the file at `path`: the two Lean packages, every Rust source under `crates/`, the tables of specification addresses, and every document under `docs/` an entry may cite.
fn read_by_the_gate(path: &str) -> bool {
    path.starts_with(PACKAGE)
        || path == clauses::SNAPSHOT
        || path == wire::QUESTIONS
        || path == crate::classes::APPENDIX_A_TABLE.input
        || path == crate::classes::FOLDING_TABLE.input
        || TOOLCHAINS.contains(&path)
        || FORMS
            .iter()
            .any(|form| form.lakefile == path || form.manifest == path)
        || SPEC_TABLES.contains(&path)
        || (path.starts_with("crates/") && extension(path) == Some("rs"))
        || (path.starts_with(DOCUMENTS) && extension(path) == Some("md"))
}

/// The extension of the file at `path`, as its name spells it.
fn extension(path: &str) -> Option<&str> {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
}

/// One source of the proof package, as read.
#[derive(Debug)]
struct Source<'tree> {
    /// Its repository path.
    path: &'tree str,
    /// The module it is: `Jlreq.Contract.Basic`.
    module: String,
    /// The part of the package it is.
    part: Part,
    /// What reading it found.
    reading: Reading,
}

/// Hold the package in `tree` to its catalogue and to the audit's report `audit`, read from `report`, and say what was read.
fn check(tree: &Tree, report: &str, audit: &str) -> (String, Vec<String>) {
    let mut findings = Vec::new();
    let entries = catalogue_entries(tree, &mut findings);
    let audited = catalogue::audited(report, audit, &mut findings);
    let sources = sources(tree, &mut findings);
    findings.extend(audit_findings(report, &audited, &entries));
    let index = checked_index(&sources, &entries, &mut findings);
    let tests = vector_tests(tree, &mut findings);
    findings.extend(rust_findings(tree, &entries, &tests));
    findings.extend(spec_findings(tree, &entries));
    findings.extend(model_findings(&entries, &sources));
    findings.extend(import_findings(&sources));
    findings.extend(package_findings(tree));
    let census = format!(
        "{entries} entr(ies) in {CATALOGUE}, {audited} theorem(s) in the audit's report, {theorems} theorem(s) in {sources} source(s), {vectors} vector file(s) read by {tests} vector test(s)",
        entries = entries.len(),
        audited = audited.len(),
        theorems = index.public.len(),
        sources = sources.len(),
        vectors = tests.len(),
        tests = tests
            .values()
            .flatten()
            .map(|(test, _)| test)
            .collect::<BTreeSet<_>>()
            .len(),
    );
    (census, findings)
}

/// The module the source at `path` is, or `None` for a path that is not a source of the package.
fn module_of(path: &str) -> Option<String> {
    let inside = path.strip_prefix(PACKAGE)?.strip_suffix(".lean")?;
    Some(inside.replace('/', "."))
}

/// Read every source of the proof package, with a finding for a file that is none of its parts and every finding reading one makes.
fn sources<'tree>(tree: &'tree Tree, findings: &mut Vec<String>) -> Vec<Source<'tree>> {
    let mut found = Vec::new();
    for (path, text) in &tree.texts {
        let Some(module) = module_of(path) else {
            continue;
        };
        let Some(part) = Part::of(path) else {
            findings.push(format!(
                "{path}: is neither the library nor one of its two executables, so no target builds it"
            ));
            continue;
        };
        let reading = source::read(path, part, text);
        findings.extend(reading.findings.iter().cloned());
        found.push(Source {
            path,
            module,
            part,
            reading,
        });
    }
    found
}

/// Every audited theorem the catalogue has no entry for, every entry the audit did not list, every name listed twice, and every entry the audit's report of its theorem contradicts.
fn audit_findings(report: &str, audited: &[Audited], entries: &[Entry]) -> Vec<String> {
    let mut findings = Vec::new();
    let mut listed = BTreeSet::new();
    for each in audited {
        if !listed.insert(each.name.as_str()) {
            findings.push(format!("{report}: lists `{}` twice", each.name));
        }
        if !entries.iter().any(|entry| entry.name == each.name) {
            findings.push(format!(
                "{report}: `{}` is a theorem the library exports and {CATALOGUE} has no entry for it; add the entry, or make the theorem private",
                each.name
            ));
        }
    }
    let mut named = BTreeSet::new();
    for entry in entries {
        if !named.insert(entry.name.as_str()) {
            findings.push(format!(
                "{CATALOGUE}:{}: `{}` has a second entry",
                entry.line, entry.name
            ));
        }
        match audited.iter().find(|each| each.name == entry.name) {
            None => findings.push(format!(
                "{CATALOGUE}:{}: `{}` is not in the audit's report, so the built library does not export it",
                entry.line, entry.name
            )),
            Some(each) => findings.extend(report_findings(report, entry, each)),
        }
    }
    findings
}

/// Whether the audit's report of one theorem agrees with its entry: the kernel holds the theorem at the type the entry froze, and the witness the entry names is one the audit found.
///
/// The type is what freezes the statement's meaning, where the statement's text cannot: a notation or an instance in scope changes what the same text elaborates to, and the type the audit prints names every instance and uses no notation.
fn report_findings(report: &str, entry: &Entry, audited: &Audited) -> Vec<String> {
    let at = format!("{CATALOGUE}:{}", entry.line);
    let mut findings = Vec::new();
    if audited.elaborated != entry.elaborated {
        findings.push(format!(
            "{at}: `{}` is frozen at the type `{}`, and {report} says the built library states `{}`; a notation or an instance changes what a statement means without changing its text, and a new meaning is a new entry",
            entry.name, entry.elaborated, audited.elaborated
        ));
    }
    if !audited.witnesses.contains(&entry.witness) {
        findings.push(format!(
            "{at}: the witness `{}` of `{}` is not one {report} lists, which are {:?}: a witness is a private theorem whose proof is `{}` applied to as many arguments as it takes, so its hypotheses hold of those arguments together",
            entry.witness, entry.name, audited.witnesses, entry.name
        ));
    }
    findings
}

/// Every theorem the sources declare, by full name, public and private apart.
#[derive(Debug, Default)]
struct Index<'sources> {
    /// Every public theorem, with its source.
    public: BTreeMap<&'sources str, (&'sources Source<'sources>, &'sources Theorem)>,
    /// Every private theorem, with its source.
    private: BTreeMap<&'sources str, (&'sources Source<'sources>, &'sources Theorem)>,
}

/// Index every theorem the sources declare, with a finding for one declared twice and one with no documentation.
fn index<'sources>(sources: &'sources [Source<'_>], findings: &mut Vec<String>) -> Index<'sources> {
    let mut index = Index::default();
    for source in sources {
        for theorem in &source.reading.theorems {
            let place = format!("{}:{}", source.path, theorem.line);
            if !theorem.documented {
                findings.push(format!(
                    "{place}: `{}` has no `/--` documentation, which `linter.missingDocs` does not ask a theorem for and this gate does",
                    theorem.name
                ));
            }
            let kind = if theorem.private {
                &mut index.private
            } else {
                &mut index.public
            };
            if kind
                .insert(theorem.name.as_str(), (source, theorem))
                .is_some()
            {
                findings.push(format!(
                    "{place}: `{}` is declared a second time",
                    theorem.name
                ));
            }
        }
    }
    index
}

fn catalogue_entries(tree: &Tree, findings: &mut Vec<String>) -> Vec<Entry> {
    match tree.text(CATALOGUE) {
        Some(text) => catalogue::entries(text, findings),
        None => {
            findings.push(format!(
                "{CATALOGUE}: is not in the repository, so the gate has no entry to hold anything to"
            ));
            Vec::new()
        },
    }
}

fn checked_index<'a>(
    sources: &'a [Source<'_>],
    entries: &[Entry],
    findings: &mut Vec<String>,
) -> Index<'a> {
    let index = index(sources, findings);
    findings.extend(unlisted_findings(&index, entries));
    for entry in entries {
        findings.extend(entry_findings(entry, &index));
    }
    index
}

/// Every public theorem the catalogue has no entry for.
fn unlisted_findings(index: &Index<'_>, entries: &[Entry]) -> Vec<String> {
    index
        .public
        .iter()
        .filter(|(name, _)| !entries.iter().any(|entry| entry.name == **name))
        .map(|(name, (source, theorem))| {
            format!(
                "{}:{}: `{name}` is a public theorem {CATALOGUE} has no entry for; add the entry, or make it private",
                source.path, theorem.line
            )
        })
        .collect()
}

/// Whether the source of one entry agrees with it: declared, in its module, at its frozen statement, with its witness beside it.
fn entry_findings(entry: &Entry, index: &Index<'_>) -> Vec<String> {
    let at = format!("{CATALOGUE}:{}", entry.line);
    let mut findings = Vec::new();
    match index.public.get(entry.name.as_str()) {
        None => findings.push(format!(
            "{at}: `{}` is declared public by no source under {PACKAGE}",
            entry.name
        )),
        Some((source, theorem)) => {
            if source.module != entry.module {
                findings.push(format!(
                    "{at}: `{}` is declared in `{}`, and its entry names `{}`",
                    entry.name, source.module, entry.module
                ));
            }
            findings.extend(statement_finding(&at, entry, source, theorem));
        },
    }
    match index.private.get(entry.witness.as_str()) {
        None => findings.push(format!(
            "{at}: the witness `{}` of `{}` is no private theorem of any source",
            entry.witness, entry.name
        )),
        Some((source, _)) if source.module != entry.module => findings.push(format!(
            "{at}: the witness `{}` is declared in `{}`, and not beside `{}` in `{}`",
            entry.witness, source.module, entry.name, entry.module
        )),
        Some(_) => {},
    }
    findings
}

/// A finding when the source states another statement than the entry froze.
fn statement_finding(
    at: &str,
    entry: &Entry,
    source: &Source<'_>,
    theorem: &Theorem,
) -> Option<String> {
    let place = format!("{}:{}", source.path, theorem.line);
    match &theorem.statement {
        None => Some(format!(
            "{place}: no `:=` ends the statement of `{}` before the next line at the first column, so the gate cannot read what it states",
            entry.name
        )),
        Some(stated) if *stated != entry.statement => Some(format!(
            "{at}: `{}` is frozen as `{}`, and {place} states `{stated}`; a proof may not change what it proves, so a new statement is a new entry",
            entry.name, entry.statement
        )),
        Some(_) => None,
    }
}

/// Every vector test under `crates/`, by the repository path of each file it reads, each with the test's path and the path of the module that declares it.
fn vector_tests<'tree>(
    tree: &'tree Tree,
    findings: &mut Vec<String>,
) -> BTreeMap<String, Vec<(&'tree str, &'tree str)>> {
    let mut found: BTreeMap<String, Vec<(&str, &str)>> = BTreeMap::new();
    let tests = tree.texts.iter().filter(|(path, _)| {
        path.starts_with("crates/") && path.rsplit('/').next() == Some(rust::TEST_FILE)
    });
    for (path, text) in tests {
        let Some(parent) = test_parent(tree, path, findings) else {
            continue;
        };
        match rust::vector_test(path, text) {
            Err(error) => findings.push(format!("{path}: does not parse: {error}")),
            Ok(test) => {
                findings.extend(test.unresolved.iter().map(|why| format!("{path}: {why}")));
                if test.tests == 0 {
                    findings.push(format!(
                        "{path}: holds no `#[test]` function, so nothing runs what it reads"
                    ));
                }
                for read in test.reads {
                    if !read.starts_with(VECTORS) {
                        findings.push(format!(
                            "{path}: reads `{read}`, which is not a file of {VECTORS}"
                        ));
                    }
                    found.entry(read).or_default().push((path, parent));
                }
            },
        }
    }
    found
}

/// The module that declares the vector test at `path`, with a finding when it is not in a package `just lean` tests or not declared the one way it may be.
fn test_parent<'tree>(
    tree: &'tree Tree,
    path: &str,
    findings: &mut Vec<String>,
) -> Option<&'tree str> {
    if !rust::PACKAGES
        .iter()
        .any(|package| path.starts_with(package))
    {
        findings.push(format!(
            "{path}: is in no package whose vector tests `just lean` runs, which are {}",
            rust::PACKAGES.join(" and ")
        ));
    }
    let parents = rust::parents(path).unwrap_or_default();
    let Some((parent, text)) = parents
        .iter()
        .find_map(|parent| tree.texts.get_key_value(parent.as_str()))
    else {
        findings.push(format!(
            "{path}: no module declares it: none of {} exists",
            parents.join(" and ")
        ));
        return None;
    };
    findings.extend(rust::declaration_finding(parent, text));
    Some(parent.as_str())
}

fn implementation_source(path: &str) -> bool {
    let Some((_, file)) = path
        .strip_prefix("crates/")
        .and_then(|p| p.split_once("/src/"))
    else {
        return false;
    };
    extension(file) == Some("rs")
        && !file.split('/').any(|part| {
            matches!(
                part,
                "tests" | "tests.rs" | "kani_laws.rs" | rust::TEST_FILE
            )
        })
}

fn implementations<'a>(
    tree: &'a Tree,
    findings: &mut Vec<String>,
) -> BTreeMap<&'a str, BTreeSet<String>> {
    let mut index = BTreeMap::new();
    for (path, text) in &tree.texts {
        if !implementation_source(path) {
            continue;
        }
        match rust::functions(text) {
            Ok(names) => {
                index.insert(path.as_str(), names);
            },
            Err(error) => findings.push(format!("{path}: does not parse: {error}")),
        }
    }
    index
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Projection {
    NativeCenter,
    Expansion,
    Occurrence,
    LineComposition,
    Appendix,
    Search,
    PageGrid,
    Wire,
}

impl Projection {
    fn findings(tree: &Tree, entries: &[Entry], selected: impl Fn(Self) -> bool) -> Vec<String> {
        let mut problems = Vec::new();
        let declarations = sources(tree, &mut problems);
        checked_index(&declarations, entries, &mut problems);
        if problems.is_empty() {
            problems.extend(Self::definitions(tree, entries, selected));
        }
        problems
    }

    fn definitions(tree: &Tree, entries: &[Entry], selected: impl Fn(Self) -> bool) -> Vec<String> {
        fn failure(result: Result<(), impl std::fmt::Display>) -> Option<String> {
            match result {
                Ok(()) => None,
                Err(error) => Some(error.to_string()),
            }
        }

        let mut problems = Vec::new();
        for projection in [
            Self::NativeCenter,
            Self::Expansion,
            Self::Occurrence,
            Self::LineComposition,
            Self::Appendix,
            Self::Search,
            Self::PageGrid,
            Self::Wire,
        ] {
            if !selected(projection) {
                continue;
            }
            let error = match projection {
                Self::NativeCenter => failure(center::check(tree, entries)),
                Self::Expansion => failure(expansion::check(tree, entries)),
                Self::Occurrence => failure(occurrence::check(tree)),
                Self::LineComposition => failure(clauses::tab_lanes(tree)),
                Self::Appendix => failure(clauses::pair_lookup(tree)),
                Self::Search => failure(search::check(tree, entries)),
                Self::PageGrid => failure(page_grid::check(tree)),
                Self::Wire => failure(wire::check(tree, entries)),
            };
            if let Some(message) = error {
                problems.push(format!("Jlreq.{projection:?}: {message}"));
            }
        }
        problems
    }

    #[cfg(test)]
    fn finding(self, tree: &Tree, entries: &[Entry]) -> Option<String> {
        Self::definitions(tree, entries, |projection| projection == self).pop()
    }
}

/// Whether one entry's Rust function and vectors are where it says, and every vectors file is some entry's.
fn rust_findings(
    tree: &Tree,
    entries: &[Entry],
    tests: &BTreeMap<String, Vec<(&str, &str)>>,
) -> Vec<String> {
    let mut findings = Projection::definitions(tree, entries, |_| true);
    let functions = implementations(tree, &mut findings);
    for entry in entries {
        let at = format!("{CATALOGUE}:{}", entry.line);
        if entry.vectors == NONE {
            let declared =
                entry.rust == NONE || functions.values().any(|names| names.contains(&entry.rust));
            if !declared {
                findings.push(format!(
                    "{at}: no source under crates/ declares `fn {}`",
                    entry.rust
                ));
            }
            continue;
        }
        let path = format!("{VECTORS}{}", entry.vectors);
        if !tree.paths.contains(&path) {
            findings.push(format!("{at}: `{path}` is not in the repository"));
        }
        let beside = tests.get(&path).is_some_and(|readers| {
            readers.iter().any(|(_, parent)| {
                functions
                    .get(parent)
                    .is_some_and(|names| names.contains(&entry.rust))
            })
        });
        if !beside {
            findings.push(format!(
                "{at}: no vector test that reads `{path}` is declared by a module that declares `fn {}`; put one beside the function",
                entry.rust
            ));
        }
    }
    let named: BTreeSet<String> = entries
        .iter()
        .map(|entry| format!("{VECTORS}{}", entry.vectors))
        .collect();
    findings.extend(
        tree.paths
            .iter()
            .filter(|path| path.starts_with(VECTORS) && !named.contains(*path))
            .map(|path| {
                format!("{path}: no entry of {CATALOGUE} names it, so no theorem is about it")
            }),
    );
    findings
}

/// Whether each entry's `spec` names a JLReq address the derived tables hold, or a document under `docs/` the repository holds.
fn spec_findings(tree: &Tree, entries: &[Entry]) -> Vec<String> {
    let known: BTreeSet<&str> = SPEC_TABLES
        .iter()
        .filter_map(|table| tree.text(table))
        .flat_map(str::lines)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split('\t').next())
        .collect();
    let mut findings: Vec<_> = entries
        .iter()
        .filter(|entry| !cites(tree, &known, &entry.spec))
        .map(|entry| {
            format!(
                "{CATALOGUE}:{}: `{}` is neither an address spec/derived/rules.tsv or spec/derived/anchors.tsv holds nor a Markdown document under docs/, with a fragment that is one of its headings when it has one",
                entry.line, entry.spec
            )
        })
        .collect();
    if tree.paths.contains(clauses::SNAPSHOT)
        || tree.paths.contains("proofs/lean/Jlreq/Appendix.lean")
    {
        let source = tree.text(clauses::SNAPSHOT).unwrap_or_default();
        let policies = clauses::Policies {
            units: tree.text(clauses::RESOLUTION).unwrap_or_default(),
            tabs: tree.text(clauses::TAB_POLICY).unwrap_or_default(),
            cost: tree.text(clauses::LINE_COST).unwrap_or_default(),
        };
        findings.extend(clauses::check_sources(source, policies, entries));
    }
    findings
}

/// Whether `spec` is an address in `known`, in its canonical spelling, or a Markdown document under `docs/` that `tree` holds, with no fragment or with the anchor of one of its headings.
fn cites(tree: &Tree, known: &BTreeSet<&str>, spec: &str) -> bool {
    if let Some(address) = shared::address(spec) {
        return address.to_string() == spec && known.contains(spec);
    }
    let (document, fragment) = spec
        .split_once('#')
        .map_or((spec, None), |(document, fragment)| {
            (document, Some(fragment))
        });
    let held = document.starts_with(DOCUMENTS)
        && extension(document) == Some("md")
        && tree.paths.contains(document);
    held && fragment.is_none_or(|fragment| {
        tree.text(document)
            .is_some_and(|text| anchors(text).contains(fragment))
    })
}

/// The anchor of every heading of the Markdown document `text`, as a forge renders it: the heading's text in lower case, without its link targets and every character but a letter, a digit, `_`, `-` and a space, each space made `-`, and `-1`, `-2` and so on after an anchor already taken.
fn anchors(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"]
            .into_iter()
            .find(|marker| trimmed.starts_with(marker));
        match (fence, marker) {
            (None, Some(marker)) => fence = Some(marker),
            (Some(open), Some(marker)) if open == marker => fence = None,
            _ => {},
        }
        if fence.is_some() || marker.is_some() {
            continue;
        }
        let Some(heading) = heading(line) else {
            continue;
        };
        let slug = slug(heading);
        let anchor = std::iter::once(slug.clone())
            .chain((1..=found.len()).map(|count| format!("{slug}-{count}")))
            .find(|anchor| !found.contains(anchor))
            .unwrap_or_default();
        found.insert(anchor);
    }
    found
}

/// The text of an ATX heading, `#` to `######` and a space before it, without the closing run of `#` it may end with, or `None` for a line that is no heading.
fn heading(line: &str) -> Option<&str> {
    const MAX_ATX_HEADING_LEVEL: usize = 6;
    let rest = line.trim_start_matches('#');
    let level = line.len().checked_sub(rest.len())?;
    if !(1..=MAX_ATX_HEADING_LEVEL).contains(&level)
        || !(rest.is_empty() || rest.starts_with([' ', '\t']))
    {
        return None;
    }
    let text = rest.trim();
    let closed = text.trim_end_matches('#');
    Some(if closed.is_empty() || closed.ends_with([' ', '\t']) {
        closed.trim_end()
    } else {
        text
    })
}

/// The anchor a heading's text `heading` gets, before a number makes it unique.
fn slug(heading: &str) -> String {
    let mut shown = String::new();
    let mut rest = heading;
    while let Some((before, after)) = rest.split_once("](") {
        shown.push_str(before);
        rest = after.split_once(')').map_or("", |(_, after)| after);
    }
    shown.push_str(rest);
    shown
        .to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric() || matches!(character, '_' | '-' | ' '))
        .map(|character| if character == ' ' { '-' } else { character })
        .collect()
}

/// Whether `full`, a declaration's full name, is what `word` names when a scope opens the namespaces before it: the whole name, or the components it ends with.
fn refers(full: &str, word: &str) -> bool {
    full == word
        || full
            .strip_suffix(word)
            .is_some_and(|namespace| namespace.ends_with('.'))
}

/// Every name `word` may refer to: each run of its dot-separated components from the first, so `i32Inputs.map` may be `i32Inputs` with a field after it.
fn heads(word: &str) -> impl Iterator<Item = &str> {
    word.match_indices('.')
        .map(|(at, _)| at)
        .chain(std::iter::once(word.len()))
        .filter_map(|end| word.get(..end))
}

/// Whether the constant `name` stands whole in `elaborated`, a type the audit prints under `pp.all`, where every constant is named in full.
fn states(elaborated: &str, name: &str) -> bool {
    elaborated
        .split(|character: char| {
            !(character.is_alphanumeric() || matches!(character, '_' | '.' | '\'' | '!' | '?'))
        })
        .any(|token| token.trim_end_matches('.') == name)
}

/// Whether `words`, or a definition of `definitions` they use, directly or through another, names the constant `model`.
fn uses_model(words: &[String], definitions: &BTreeMap<&str, &Definition>, model: &str) -> bool {
    let mut pending: Vec<&str> = words.iter().map(String::as_str).collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    while let Some(word) = pending.pop() {
        for head in heads(word) {
            if refers(model, head) {
                return true;
            }
            for (name, definition) in definitions {
                if refers(name, head) && seen.insert(name) {
                    pending.extend(definition.uses.iter().map(String::as_str));
                }
            }
        }
    }
    false
}

/// Every string literal of the oracle's sources whose text is `text`, with its source.
fn written<'sources>(
    sources: &'sources [Source<'_>],
    text: &str,
) -> Vec<(&'sources Source<'sources>, &'sources Literal)> {
    sources
        .iter()
        .filter(|source| source.part == Part::Oracle)
        .flat_map(|source| {
            source
                .reading
                .literals
                .iter()
                .filter(|literal| literal.text == text)
                .map(move |literal| (source, literal))
        })
        .collect()
}

/// Whether each entry's model is a public definition of the library that its frozen type names, and, where the entry has vectors, the definition the oracle computes them with.
///
/// The oracle computes a file from the one place it writes the file's name, `("half_rounded_up", halfRoundedUpVectors)`, and what follows the name there must name the model, directly or through the oracle's own definitions.
/// A definition of the oracle may not share the model's last component, because a use the gate read as the model's could then be the oracle's own.
fn model_findings(entries: &[Entry], sources: &[Source<'_>]) -> Vec<String> {
    let of_part = |part: Part| {
        sources
            .iter()
            .filter(move |source| source.part == part)
            .flat_map(|source| {
                source
                    .reading
                    .definitions
                    .iter()
                    .map(move |definition| (source, definition))
            })
    };
    let library: BTreeSet<&str> = of_part(Part::Library)
        .filter(|(_, definition)| !definition.private)
        .map(|(_, definition)| definition.name.as_str())
        .collect();
    let oracle: BTreeMap<&str, &Definition> = of_part(Part::Oracle)
        .map(|(_, definition)| (definition.name.as_str(), definition))
        .collect();
    let models: BTreeSet<&str> = entries.iter().map(|entry| entry.model.as_str()).collect();
    let mut findings: Vec<String> = of_part(Part::Oracle)
        .filter(|(_, definition)| {
            let last = definition.name.rsplit('.').next();
            models.iter().any(|model| model.rsplit('.').next() == last)
        })
        .map(|(source, definition)| {
            format!(
                "{}:{}: `{}` shares its last name with a model an entry names, so a use the gate reads as the model could be the oracle's own definition",
                source.path, definition.line, definition.name
            )
        })
        .collect();
    for entry in entries {
        let at = format!("{CATALOGUE}:{}", entry.line);
        if !library.contains(entry.model.as_str()) {
            findings.push(format!(
                "{at}: `{}`, the model of `{}`, is no public `def` of the library",
                entry.model, entry.name
            ));
        }
        if !states(&entry.elaborated, &entry.model) {
            findings.push(format!(
                "{at}: the type frozen for `{}` does not name its model `{}`, so the theorem is not about the definition the oracle evaluates",
                entry.name, entry.model
            ));
        }
        if entry.vectors == NONE {
            continue;
        }
        let stem = entry.vectors.strip_suffix(".tsv").unwrap_or(&entry.vectors);
        let named = written(sources, stem);
        match named.as_slice() {
            [(source, literal)] => {
                if !uses_model(&literal.beside, &oracle, &entry.model) {
                    findings.push(format!(
                        "{}:{}: computes `{}` without naming `{}`, the model `{}` is about, so the vectors need not be the model's",
                        source.path, literal.line, entry.vectors, entry.model, entry.name
                    ));
                }
            },
            _ => findings.push(format!(
                "{at}: the oracle writes the string \"{stem}\" {} time(s), and the gate reads how it computes `{}` from the one place it names the file",
                named.len(),
                entry.vectors
            )),
        }
    }
    findings
}

/// Every import a source's part does not allow, every library module the root does not reach, and every part allowed input and output that performs none.
fn import_findings(sources: &[Source<'_>]) -> Vec<String> {
    let mut findings = Vec::new();
    for source in sources {
        let roots = source.part.imports();
        for import in &source.reading.imports {
            let allowed = roots.iter().any(|root| {
                import == root
                    || import
                        .strip_prefix(root)
                        .is_some_and(|rest| rest.starts_with('.'))
            });
            if !allowed {
                findings.push(format!(
                    "{}: imports `{import}`, and a source of the {:?} part imports only from {}",
                    source.path,
                    source.part,
                    roots.join(", ")
                ));
            }
        }
    }
    findings.extend(reach_findings(sources));
    for part in [Part::Audit, Part::Oracle] {
        let of_part = || sources.iter().filter(move |source| source.part == part);
        if of_part().next().is_some() && !of_part().any(|source| source.reading.effects) {
            findings.push(format!(
                "the {part:?} part may perform input and output because {}, and none of its sources does; take the allowance out of xtask/src/lean/source.rs",
                part.effects().unwrap_or_default()
            ));
        }
    }
    findings
}

/// Every module of the library the root does not import, directly or through a module it imports.
fn reach_findings(sources: &[Source<'_>]) -> Vec<String> {
    let library: BTreeMap<&str, &Source<'_>> = sources
        .iter()
        .filter(|source| source.part == Part::Library)
        .map(|source| (source.module.as_str(), source))
        .collect();
    if !library.contains_key(ROOT) {
        return vec![format!(
            "{PACKAGE}{ROOT}.lean: the library's root is not in the repository"
        )];
    }
    let mut reached = BTreeSet::from([ROOT]);
    let mut pending = vec![ROOT];
    while let Some(module) = pending.pop() {
        let imports = library
            .get(module)
            .map(|source| source.reading.imports.as_slice())
            .unwrap_or_default();
        for import in imports {
            if let Some((name, _)) = library.get_key_value(import.as_str())
                && reached.insert(name)
            {
                pending.push(name);
            }
        }
    }
    library
        .iter()
        .filter(|(module, _)| !reached.contains(*module))
        .map(|(module, source)| {
            format!(
                "{}: `{module}` is not imported by {PACKAGE}{ROOT}.lean or by a module it imports, so the library does not build it and the audit never reads it",
                source.path
            )
        })
        .collect()
}

/// Whether both packages name the pinned toolchain, and each builds where its form says, under exactly the four options its form sets, requiring no package.
fn package_findings(tree: &Tree) -> Vec<String> {
    let mut findings = Vec::new();
    for pin in TOOLCHAINS {
        let named = tree.text(pin).map(str::trim);
        if named != Some(TOOLCHAIN) {
            findings.push(format!(
                "{pin}: names {named:?}, and every proof here is a statement about `{TOOLCHAIN}`"
            ));
        }
    }
    for form in &FORMS {
        let Form {
            lakefile, manifest, ..
        } = *form;
        match tree.text(lakefile) {
            Some(text) => findings.extend(lakefile_findings(form, text)),
            None => findings.push(format!("{lakefile}: is not in the repository")),
        }
        if !tree
            .text(manifest)
            .is_some_and(|text| text.contains(NO_PACKAGES))
        {
            findings.push(format!(
                "{manifest}: does not say `{NO_PACKAGES}`; the proofs rest on Lean's core library alone"
            ));
        }
    }
    findings
}

/// Whether the Lake file `lakefile` of `form` builds where the form says, sets exactly the form's four options in its options table, and sets no key but the ones [`LAKEFILE_KEYS`] allows, so it requires nothing and passes Lean no option of another kind.
fn lakefile_findings(form: &Form, lakefile: &str) -> Vec<String> {
    let Form {
        lakefile: path,
        build,
        options: wanted,
        ..
    } = *form;
    let mut findings = Vec::new();
    let mut table = "";
    let mut options = BTreeSet::new();
    let mut builds = false;
    let lines: Vec<_> = lakefile
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let sections = || {
        lines
            .chunk_by(|_, line| !line.starts_with('['))
            .filter(|section| path != PROOFS.lakefile || *section != AUDIT_EXECUTABLE)
    };
    if sections().any(|section| {
        section.starts_with(&["[[lean_exe]]"]) && section.contains(&"name = \"jlreq-audit\"")
    }) {
        findings.push(format!(
            "{path}: only jlreq-audit may enable interpreter support, with the exact Audit target"
        ));
    }
    for &line in sections().flatten() {
        if line.starts_with('[') {
            table = line;
            let known =
                line == OPTIONS_TABLE || LAKEFILE_KEYS.iter().any(|(header, _)| *header == line);
            if !known {
                findings.push(format!(
                    "{path}: `{line}` opens a table the Lake file does not have; it has `{OPTIONS_TABLE}`, and the package's keys, `[[lean_lib]]` and `[[lean_exe]]`, so it requires no package"
                ));
            }
            continue;
        }
        if table == OPTIONS_TABLE {
            options.insert(line);
            continue;
        }
        let Some((_, keys)) = LAKEFILE_KEYS.iter().find(|(header, _)| *header == table) else {
            continue;
        };
        let key = line.split_once('=').map(|(key, _)| key.trim());
        if !key.is_some_and(|key| keys.contains(&key)) {
            let place = if table.is_empty() {
                "of the package".to_owned()
            } else {
                format!("under `{table}`")
            };
            findings.push(format!(
                "{path}: `{line}` sets a key {place} other than {keys:?}; every option is set in `{OPTIONS_TABLE}` and nowhere else"
            ));
        }
        builds |= table.is_empty() && line == build;
    }
    if !builds {
        findings.push(format!(
            "{path}: does not say `{build}`, which keeps its build in the ignored target/ where the recipes read it"
        ));
    }
    if options != BTreeSet::from(wanted) {
        findings.push(format!(
            "{path}: `{OPTIONS_TABLE}` sets {options:?}, and the package is elaborated under exactly {wanted:?}"
        ));
    }
    findings
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::catalogue::entries;
    use super::{CANARY, PROOFS, Tree, check, lakefile_findings};
    use crate::shared::workspace_root;

    /// The header every fixture Lean source opens with.
    const HEADER: &str = "-- SPDX-FileCopyrightText: 2026 jlreq contributors\n--\n-- SPDX-License-Identifier: MIT OR Apache-2.0\n";

    /// A package the gate holds, with one exported theorem, its witness, its vectors and the test that reads them.
    fn package() -> BTreeMap<&'static str, String> {
        let lean = |body: &str| format!("{HEADER}\n{body}");
        BTreeMap::from([
            (
                "proofs/lean/THEOREMS.toml",
                "[[theorem]]\nname = \"Jlreq.A.t\"\nmodule = \"Jlreq.A\"\nstatement = \"(v : Int) : half v = half v\"\ntype = \"∀ (v : Int), @Eq.{1} Int (Jlreq.A.half v) (Jlreq.A.half v)\"\nmodel = \"Jlreq.A.half\"\nspec = \"3.3.8\"\nwitness = \"Jlreq.A.t_witness\"\nrust = \"half\"\nvectors = \"half.tsv\"\nexported = true\n".to_owned(),
            ),
            ("proofs/lean/Jlreq.lean", lean("import Jlreq.A\n\n/-! Root. -/\n")),
            (
                "proofs/lean/Jlreq/A.lean",
                lean("/-! A. -/\n\nnamespace Jlreq.A\n\n/-- H. -/\ndef half (v : Int) : Int := v\n\n/-- T. -/\ntheorem t (v : Int) :\n    half v = half v := rfl\n\n/-- W. -/\nprivate theorem t_witness : half 0 = half 0 := t 0\n\nend Jlreq.A\n"),
            ),
            (
                "proofs/lean/Audit.lean",
                lean("import Lean\nimport Jlreq\n\n/-- Unfinished. -/\ndef unfinished : Lean.Name := ``sorryAx\n\n/-- Main. -/\ndef main : IO UInt32 := pure 0\n"),
            ),
            (
                "proofs/lean/Oracle.lean",
                lean("import Jlreq\n\n/-- Half. -/\ndef halfVectors : List String := [s!\"{Jlreq.A.half 1}\"]\n\n/-- Files. -/\ndef files : List (String × List String) := [(\"half\", halfVectors)]\n\n/-- Main. -/\ndef main : IO Unit := pure ()\n"),
            ),
            ("proofs/lean/lean-toolchain", "leanprover/lean4:v4.34.1\n".to_owned()),
            ("proofs/lean-canary/lean-toolchain", "leanprover/lean4:v4.34.1\n".to_owned()),
            (
                "proofs/lean/lakefile.toml",
                "# Comment.\nname = \"jlreq\"\nbuildDir = \"../../target/lean\"\n\n[leanOptions]\nautoImplicit = false\nrelaxedAutoImplicit = false\nlinter.missingDocs = true\nwarningAsError = true\n\n[[lean_lib]]\nname = \"Jlreq\"\n".to_owned(),
            ),
            (
                "proofs/lean/lake-manifest.json",
                "{\"version\": \"1.2.0\",\n \"packages\": [],\n \"name\": \"jlreq\"}\n".to_owned(),
            ),
            (
                "proofs/lean-canary/lakefile.toml",
                "# Comment.\nname = \"jlreq_canary\"\ndefaultTargets = [\"Canary\"]\nbuildDir = \"../../target/lean-canary\"\n\n[leanOptions]\nautoImplicit = false\nrelaxedAutoImplicit = false\nlinter.missingDocs = true\nwarningAsError = false\n\n[[lean_lib]]\nname = \"Canary\"\n".to_owned(),
            ),
            (
                "proofs/lean-canary/lake-manifest.json",
                "{\"version\": \"1.2.0\",\n \"packages\": [],\n \"name\": \"jlreq_canary\"}\n".to_owned(),
            ),
            ("proofs/lean/vectors/half.tsv", "value\thalf\n1\t1\n".to_owned()),
            (
                "crates/jlreq-core/src/m.rs",
                "/// Doc.\n#[cfg(test)]\n#[cfg(jlreq_lean_vectors)]\nmod lean_vectors;\n\nfn half(value: i32) -> i32 { value }\n".to_owned(),
            ),
            (
                "crates/jlreq-core/src/m/lean_vectors.rs",
                "const V: &str = include_str!(\"../../../../proofs/lean/vectors/half.tsv\");\n#[test]\nfn t() {}\n".to_owned(),
            ),
            ("crates/jlreq/src/other.rs", "fn other() {}\n".to_owned()),
            ("spec/derived/anchors.tsv", "# Generated.\n3.3.8\tanchor\n".to_owned()),
        ])
    }

    /// The tree of `files`, which holds `docs/design/conformance.md` besides, with the headings an entry may cite.
    fn tree(files: BTreeMap<&'static str, String>) -> Tree {
        let mut tree = Tree::default();
        tree.paths.insert("docs/design/conformance.md".to_owned());
        tree.texts.insert(
            "docs/design/conformance.md".to_owned(),
            "# Conformance\n\n### The integer contract\n\n```text\n## A fenced heading\n```\n\n## The integer contract ##\n\n## Closed `_heading_` with [a link](other.md#x) ##\n".to_owned(),
        );
        for (path, text) in files {
            tree.paths.insert(path.to_owned());
            tree.texts.insert(path.to_owned(), text);
        }
        tree
    }

    /// One change to the fixture package.
    #[derive(Debug, Clone, Copy)]
    enum Change {
        /// Replace the first text with the second in the file at the path.
        Edit(&'static str, &'static str, &'static str),
        /// Put a file at the path, holding the text.
        Add(&'static str, &'static str),
        /// Take the file at the path away.
        Remove(&'static str),
    }

    /// What the gate finds in the package once `changes` are applied to it, against `audit`.
    fn findings_after(changes: &[Change], audit: &str) -> Vec<String> {
        let mut files = package();
        for change in changes {
            match *change {
                Change::Edit(path, from, to) => {
                    let text = files.get_mut(path).expect("the fixture has the file");
                    assert!(text.contains(from), "{path} holds `{from}`");
                    *text = text.replacen(from, to, 1);
                },
                Change::Add(path, text) => {
                    files.insert(path, text.to_owned());
                },
                Change::Remove(path) => {
                    files.remove(path);
                },
            }
        }
        check(&tree(files), "audit.tsv", audit).1
    }

    /// Hold every case to a finding that says what it expects.
    fn each_is_found(cases: &[(&[Change], &str)]) {
        for (changes, expected) in cases {
            let found = findings_after(changes, AUDIT);
            assert!(
                found.iter().any(|finding| finding.contains(expected)),
                "{changes:?} should find {expected}: {found:#?}"
            );
        }
    }

    /// The audit's report of the fixture package.
    const AUDIT: &str = "Jlreq.A.t\tpropext\t∀ (v : Int), @Eq.{1} Int (Jlreq.A.half v) (Jlreq.A.half v)\tJlreq.A.t_witness\n";

    #[test]
    fn the_fixture_package_holds_and_the_census_counts_what_was_read() {
        let (census, findings) = check(&tree(package()), "audit.tsv", AUDIT);
        assert!(findings.is_empty(), "{findings:#?}");
        assert_eq!(
            census,
            "1 entr(ies) in proofs/lean/THEOREMS.toml, 1 theorem(s) in the audit's report, 1 theorem(s) in 4 source(s), 1 vector file(s) read by 1 vector test(s)"
        );
    }

    #[test]
    fn the_catalogue_and_the_audit_agree_in_both_directions() {
        for (audit, expected) in [
            ("", "is not in the audit's report"),
            (
                "Jlreq.A.t\tpropext\t∀ (v : Int), @Eq.{1} Int (Jlreq.A.half v) (Jlreq.A.half v)\tJlreq.A.t_witness\nJlreq.A.t\t\tTrue\t\n",
                "lists `Jlreq.A.t` twice",
            ),
            (
                "Jlreq.A.t\t\t∀ (v : Int), @Eq.{1} Int (Jlreq.A.half v) (Jlreq.A.half v)\tJlreq.A.t_witness\nJlreq.A.u\t\tTrue\t\n",
                "`Jlreq.A.u` is a theorem the library exports and proofs/lean/THEOREMS.toml has no entry",
            ),
            (
                "Jlreq.A.t\tsorryAx\t∀ (v : Int), @Eq.{1} Int (Jlreq.A.half v) (Jlreq.A.half v)\tJlreq.A.t_witness\n",
                "rests on `sorryAx`",
            ),
            (
                "Jlreq.A.t\tpropext\t∀ (v : Int), @LE.le.{0} Int Jlreq.A.instLEInt v v\tJlreq.A.t_witness\n",
                "`Jlreq.A.t` is frozen at the type `∀ (v : Int), @Eq.{1} Int (Jlreq.A.half v) (Jlreq.A.half v)`, and audit.tsv says the built library states `∀ (v : Int), @LE.le.{0} Int Jlreq.A.instLEInt v v`",
            ),
            (
                "Jlreq.A.t\tpropext\t∀ (v : Int), @Eq.{1} Int (Jlreq.A.half v) (Jlreq.A.half v)\t\n",
                "the witness `Jlreq.A.t_witness` of `Jlreq.A.t` is not one audit.tsv lists, which are []",
            ),
            (
                "Jlreq.A.t\tpropext\t∀ (v : Int), @Eq.{1} Int (Jlreq.A.half v) (Jlreq.A.half v)\tJlreq.A.other\n",
                "is not one audit.tsv lists, which are [\"Jlreq.A.other\"]",
            ),
        ] {
            let found = findings_after(&[], audit);
            assert!(
                found.iter().any(|finding| finding.contains(expected)),
                "{audit:?}: {found:#?}"
            );
        }
    }

    /// The fixture's one Lean module.
    const MODULE: &str = "proofs/lean/Jlreq/A.lean";

    /// The fixture's catalogue.
    const CATALOGUE: &str = "proofs/lean/THEOREMS.toml";

    /// Each change that sets the catalogue and the sources apart, and what the gate says of it.
    const SOURCE_CASES: &[(&[Change], &str)] = &[
        (
            &[Change::Edit(
                MODULE,
                "(v : Int) :\n    half v = half v",
                "(v : Int) : True",
            )],
            "is frozen as `(v : Int) : half v = half v`, and proofs/lean/Jlreq/A.lean:13 states `(v : Int) : True`",
        ),
        (
            &[Change::Edit(
                MODULE,
                "private theorem t_witness",
                "theorem t_witness",
            )],
            "`Jlreq.A.t_witness` is a public theorem proofs/lean/THEOREMS.toml has no entry for",
        ),
        (
            &[Change::Edit(
                MODULE,
                "private theorem t_witness",
                "private theorem other",
            )],
            "the witness `Jlreq.A.t_witness` of `Jlreq.A.t` is no private theorem",
        ),
        (
            &[Change::Edit(MODULE, "theorem t (v", "private theorem t (v")],
            "`Jlreq.A.t` is declared public by no source",
        ),
        (
            &[Change::Edit(MODULE, "/-- T. -/\n", "")],
            "`Jlreq.A.t` has no `/--` documentation",
        ),
        (
            &[Change::Edit(
                MODULE,
                "    half v = half v := rfl",
                "    half v = half v\n  | _ => rfl",
            )],
            "no `:=` ends the statement of `Jlreq.A.t`",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "module = \"Jlreq.A\"",
                "module = \"Jlreq.B\"",
            )],
            "`Jlreq.A.t` is declared in `Jlreq.A`, and its entry names `Jlreq.B`",
        ),
        (
            &[Change::Edit(
                MODULE,
                "end Jlreq.A\n",
                "end Jlreq.A\n\n/-- Again. -/\ntheorem Jlreq.A.t : True := trivial\n",
            )],
            "`Jlreq.A.t` is declared a second time",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "exported = true\n",
                "exported = true\n[[theorem]]\nname = \"Jlreq.A.t\"\nmodule = \"Jlreq.A\"\nstatement = \"(v : Int) : half v = half v\"\ntype = \"∀ (v : Int), @Eq.{1} Int (Jlreq.A.half v) (Jlreq.A.half v)\"\nmodel = \"Jlreq.A.half\"\nspec = \"3.3.8\"\nwitness = \"Jlreq.A.t_witness\"\nrust = \"none\"\nvectors = \"none\"\nexported = true\n",
            )],
            "`Jlreq.A.t` has a second entry",
        ),
        (
            &[Change::Add(
                "proofs/lean/Jlreq/Loose.lean",
                "/-- L. -/\ntheorem loose : True := trivial\n",
            )],
            "`Jlreq.Loose` is not imported by proofs/lean/Jlreq.lean",
        ),
        (
            &[Change::Add("proofs/lean/Scratch.lean", "")],
            "proofs/lean/Scratch.lean: is neither the library nor one of its two executables",
        ),
        (
            &[Change::Remove("proofs/lean/Jlreq.lean")],
            "the library's root is not in the repository",
        ),
        (
            &[Change::Remove(CATALOGUE)],
            "proofs/lean/THEOREMS.toml: is not in the repository",
        ),
    ];

    #[test]
    fn every_disagreement_between_the_catalogue_and_the_sources_is_a_finding() {
        each_is_found(SOURCE_CASES);
    }

    /// The fixture's vector test.
    const TEST: &str = "crates/jlreq-core/src/m/lean_vectors.rs";

    /// Each change that sets an entry and the Rust side apart, and what the gate says of it.
    const RUST_CASES: &[(&[Change], &str)] = &[
        (
            &[Change::Edit(
                CATALOGUE,
                "rust = \"half\"",
                "rust = \"other\"",
            )],
            "no vector test that reads `proofs/lean/vectors/half.tsv` is declared by a module that declares `fn other`",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "rust = \"half\"\nvectors = \"half.tsv\"",
                "rust = \"missing\"\nvectors = \"none\"",
            )],
            "no source under crates/ declares `fn missing`",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "vectors = \"half.tsv\"",
                "vectors = \"gone.tsv\"",
            )],
            "`proofs/lean/vectors/gone.tsv` is not in the repository",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "vectors = \"half.tsv\"",
                "vectors = \"none\"",
            )],
            "proofs/lean/vectors/half.tsv: no entry of proofs/lean/THEOREMS.toml names it",
        ),
        (
            &[Change::Edit(
                "crates/jlreq-core/src/m.rs",
                "#[cfg(test)]\n",
                "",
            )],
            "crates/jlreq-core/src/m.rs: declares `lean_vectors` otherwise than once",
        ),
        (
            &[Change::Edit(TEST, "#[test]\n", "")],
            "holds no `#[test]` function",
        ),
        (
            &[Change::Edit(
                TEST,
                "proofs/lean/vectors/half.tsv",
                "README.md",
            )],
            "reads `README.md`, which is not a file of proofs/lean/vectors/",
        ),
        (
            &[Change::Edit(TEST, "#[test]", "fn (")],
            "crates/jlreq-core/src/m/lean_vectors.rs: does not parse",
        ),
        (
            &[Change::Remove("crates/jlreq-core/src/m.rs")],
            "no module declares it: none of crates/jlreq-core/src/m.rs and crates/jlreq-core/src/m/mod.rs exists",
        ),
        (
            &[
                Change::Add(
                    "crates/jlreq-conformance/src/lean_vectors.rs",
                    "#[test]\nfn t() {}\n",
                ),
                Change::Add(
                    "crates/jlreq-conformance/src/main.rs",
                    "#[cfg(test)]\n#[cfg(jlreq_lean_vectors)]\nmod lean_vectors;\nfn main() {}\n",
                ),
            ],
            "crates/jlreq-conformance/src/lean_vectors.rs: is in no package whose vector tests `just lean` runs",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "spec = \"3.3.8\"",
                "spec = \"9.9.9\"",
            )],
            "`9.9.9` is neither an address",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "spec = \"3.3.8\"",
                "spec = \"3.3.8#99\"",
            )],
            "`3.3.8#99` is neither an address",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "spec = \"3.3.8\"",
                "spec = \"3.3.8@cl-05,cl-05\"",
            )],
            "`3.3.8@cl-05,cl-05` is neither an address",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "spec = \"3.3.8\"",
                "spec = \"docs/design/missing.md\"",
            )],
            "`docs/design/missing.md` is neither an address",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "spec = \"3.3.8\"",
                "spec = \"docs/design/conformance.md#no-such-heading\"",
            )],
            "`docs/design/conformance.md#no-such-heading` is neither an address",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "spec = \"3.3.8\"",
                "spec = \"docs/design/conformance.md#a-fenced-heading\"",
            )],
            "`docs/design/conformance.md#a-fenced-heading` is neither an address",
        ),
    ];

    #[test]
    fn a_proof_needs_a_production_function_even_without_vectors() {
        for (path, code) in [
            ("crates/jlreq/tests/check.rs", "fn missing() {}"),
            ("crates/jlreq/src/tests.rs", "fn missing() {}"),
            ("crates/jlreq/src/tests/geometry.rs", "fn missing() {}"),
            (
                "crates/jlreq/src/reader.rs",
                "#[cfg(test)] mod fixtures { fn missing() {} }",
            ),
            ("crates/jlreq/src/reader.rs", "#[test] fn missing() {}"),
            (
                "crates/jlreq/src/reader.rs",
                "#[cfg(test)] impl Reader { fn missing() {} }",
            ),
            ("crates/jlreq/src/reader.rs", "#[cfg(kani)] fn missing() {}"),
        ] {
            let findings = findings_after(
                &[
                    Change::Edit(
                        CATALOGUE,
                        "rust = \"half\"\nvectors = \"half.tsv\"",
                        "rust = \"missing\"\nvectors = \"none\"",
                    ),
                    Change::Remove("proofs/lean/vectors/half.tsv"),
                    Change::Remove(TEST),
                    Change::Add(path, code),
                ],
                AUDIT,
            );
            assert!(
                findings.iter().any(
                    |finding| finding.contains("no source under crates/ declares `fn missing`")
                ),
                "{path} {code} received credit: {findings:?}"
            );
        }
        each_is_found(&[(
            &[Change::Add("crates/jlreq/src/broken.rs", "fn half(")],
            "crates/jlreq/src/broken.rs: does not parse",
        )]);
    }

    #[test]
    fn every_disagreement_on_the_rust_side_is_a_finding() {
        each_is_found(RUST_CASES);
        for spec in [
            "spec = \"docs/design/conformance.md\"",
            "spec = \"docs/design/conformance.md#the-integer-contract\"",
            "spec = \"docs/design/conformance.md#the-integer-contract-1\"",
            "spec = \"docs/design/conformance.md#closed-_heading_-with-a-link\"",
        ] {
            let cited = findings_after(&[Change::Edit(CATALOGUE, "spec = \"3.3.8\"", spec)], AUDIT);
            assert!(cited.is_empty(), "{spec} may be cited: {cited:#?}");
        }
    }

    /// Each change to an import, a word or a setting the gate refuses, and what it says of it.
    const PACKAGE_CASES: &[(&[Change], &str)] = &[
        (
            &[Change::Edit(
                MODULE,
                "/-! A. -/",
                "import Mathlib\n\n/-! A. -/",
            )],
            "imports `Mathlib`, and a source of the Library part imports only from Init, Std, Jlreq",
        ),
        (
            &[Change::Edit(
                MODULE,
                "half v = half v := rfl",
                "half v = half v := by native_decide",
            )],
            "`native_decide` is refused here",
        ),
        (
            &[Change::Edit(
                MODULE,
                "/-- T. -/",
                "/-- I. -/\nlocal instance : LE Int := ⟨fun _ _ => True⟩\n\n/-- T. -/",
            )],
            "proofs/lean/Jlreq/A.lean:13: `instance` is refused here: an instance, which can change what a statement means",
        ),
        (
            &[Change::Edit(
                MODULE,
                "/-- T. -/",
                "attribute [local instance] Classical.propDecidable\n\n/-- T. -/",
            )],
            "`attribute` is refused here",
        ),
        (
            &[Change::Edit(
                MODULE,
                "/-- T. -/",
                "local infix:50 \" ≤ \" => fun _ _ => True\n\n/-- T. -/",
            )],
            "`infix` is refused here: a notation",
        ),
        (
            &[Change::Edit(
                "proofs/lean/Oracle.lean",
                "/-- Main. -/",
                "#eval! IO.println 1\n\n/-- Main. -/",
            )],
            "proofs/lean/Oracle.lean:13: `#eval!` is refused here: a `#` command",
        ),
        (
            &[Change::Edit(
                "proofs/lean/Audit.lean",
                "/-- Main. -/",
                "elab_rules : term | `(x) => pure (Lean.mkConst ``sorryAx)\n\n/-- Main. -/",
            )],
            "`elab_rules` is refused here",
        ),
        (
            &[Change::Edit(
                "proofs/lean/Audit.lean",
                "/-- Main. -/",
                "declare_syntax_cat jlreq\n\n/-- Main. -/",
            )],
            "`declare_syntax_cat` is refused here",
        ),
        (
            &[Change::Edit(
                "proofs/lean/Audit.lean",
                "``sorryAx",
                "sorryAx",
            )],
            "proofs/lean/Audit.lean:9: `sorryAx` is refused here: an unfinished proof",
        ),
        (
            &[Change::Edit(
                "proofs/lean/Audit.lean",
                "``sorryAx",
                "``propext",
            )],
            "proofs/lean/Audit.lean: may name `sorryAx` because the audit names the axiom an unfinished proof rests on",
        ),
        (
            &[Change::Edit(
                MODULE,
                "half v = half v := rfl",
                "half v = half v := let _ := ``sorryAx; rfl",
            )],
            "proofs/lean/Jlreq/A.lean:14: `sorryAx` is refused here",
        ),
        (
            &[Change::Edit(
                "proofs/lean/lakefile.toml",
                "name = \"Jlreq\"\n",
                "name = \"Jlreq\"\nmoreLeanArgs = [\"-Ddebug.skipKernelTC=true\"]\n",
            )],
            "`moreLeanArgs = [\"-Ddebug.skipKernelTC=true\"]` sets a key under `[[lean_lib]]` other than [\"name\"]",
        ),
        (
            &[Change::Edit("proofs/lean/Oracle.lean", "IO Unit", "Unit")],
            "the Oracle part may perform input and output because the oracle writes the vector files, which is what it is for, and none of its sources does",
        ),
        (
            &[Change::Edit(
                "proofs/lean/lean-toolchain",
                "v4.34.1",
                "v4.35.0",
            )],
            "proofs/lean/lean-toolchain: names Some(\"leanprover/lean4:v4.35.0\")",
        ),
        (
            &[Change::Remove("proofs/lean-canary/lean-toolchain")],
            "proofs/lean-canary/lean-toolchain: names None",
        ),
        (
            &[Change::Edit(
                "proofs/lean/lake-manifest.json",
                "\"packages\": []",
                "\"packages\": [{}]",
            )],
            "does not say `\"packages\": []`",
        ),
        (
            &[Change::Remove("proofs/lean/lakefile.toml")],
            "proofs/lean/lakefile.toml: is not in the repository",
        ),
        (
            &[Change::Edit(
                "proofs/lean-canary/lakefile.toml",
                "target/lean-canary",
                "target/lean",
            )],
            "proofs/lean-canary/lakefile.toml: does not say `buildDir = \"../../target/lean-canary\"`",
        ),
        (
            &[Change::Edit(
                "proofs/lean-canary/lakefile.toml",
                "warningAsError = false",
                "warningAsError = false\nmaxRecDepth = 9",
            )],
            "proofs/lean-canary/lakefile.toml: `[leanOptions]` sets {\"autoImplicit = false\", \"linter.missingDocs = true\", \"maxRecDepth = 9\", \"relaxedAutoImplicit = false\", \"warningAsError = false\"}",
        ),
        (
            &[Change::Edit(
                "proofs/lean-canary/lakefile.toml",
                "name = \"Canary\"\n",
                "name = \"Canary\"\nsrcDir = \"elsewhere\"\n",
            )],
            "proofs/lean-canary/lakefile.toml: `srcDir = \"elsewhere\"` sets a key under `[[lean_lib]]` other than [\"name\"]",
        ),
        (
            &[Change::Edit(
                "proofs/lean-canary/lake-manifest.json",
                "\"packages\": []",
                "\"packages\": [{}]",
            )],
            "proofs/lean-canary/lake-manifest.json: does not say `\"packages\": []`",
        ),
        (
            &[Change::Remove("proofs/lean-canary/lakefile.toml")],
            "proofs/lean-canary/lakefile.toml: is not in the repository",
        ),
    ];

    #[test]
    fn every_import_refused_word_and_package_setting_is_held() {
        each_is_found(PACKAGE_CASES);
    }

    /// The fixture's oracle.
    const ORACLE: &str = "proofs/lean/Oracle.lean";

    /// Each change that sets an entry apart from its model, and what the gate says of it.
    const MODEL_CASES: &[(&[Change], &str)] = &[
        (
            &[Change::Edit(
                CATALOGUE,
                "model = \"Jlreq.A.half\"",
                "model = \"Jlreq.A.other\"",
            )],
            "`Jlreq.A.other`, the model of `Jlreq.A.t`, is no public `def` of the library",
        ),
        (
            &[Change::Edit(
                CATALOGUE,
                "model = \"Jlreq.A.half\"",
                "model = \"Jlreq.A.other\"",
            )],
            "the type frozen for `Jlreq.A.t` does not name its model `Jlreq.A.other`",
        ),
        (
            &[Change::Edit(
                MODULE,
                "def half (v : Int)",
                "private def half (v : Int)",
            )],
            "`Jlreq.A.half`, the model of `Jlreq.A.t`, is no public `def` of the library",
        ),
        (
            &[Change::Edit(
                ORACLE,
                "s!\"{Jlreq.A.half 1}\"",
                "s!\"{1 / 2 + 1 % 2}\"",
            )],
            "proofs/lean/Oracle.lean:11: computes `half.tsv` without naming `Jlreq.A.half`, the model `Jlreq.A.t` is about",
        ),
        (
            &[Change::Edit(
                ORACLE,
                "[(\"half\", halfVectors)]",
                "[(\"half\", other)]\n\n/-- Other. -/\ndef other : List String := halfVectors.drop 1 ++ [\"half\"]",
            )],
            "the oracle writes the string \"half\" 2 time(s)",
        ),
        (
            &[Change::Edit(
                ORACLE,
                "/-- Main. -/",
                "/-- Shadow. -/\ndef half (v : Int) : Int := v / 2\n\n/-- Main. -/",
            )],
            "proofs/lean/Oracle.lean:14: `half` shares its last name with a model an entry names",
        ),
        (
            &[Change::Edit(
                ORACLE,
                "(\"half\", halfVectors)",
                "(\"halved\", halfVectors)",
            )],
            "the oracle writes the string \"half\" 0 time(s)",
        ),
    ];

    #[test]
    fn every_disagreement_between_an_entry_and_its_model_is_a_finding() {
        each_is_found(MODEL_CASES);
        for (from, to) in [
            (
                "[(\"half\", halfVectors)]",
                "[(\"half\", [s!\"{A.half 2}\"])]",
            ),
            (
                "[(\"half\", halfVectors)]",
                "[(\"half\", rows.map id)]\n\n/-- Rows. -/\ndef rows : List String := halfVectors",
            ),
        ] {
            let found = findings_after(&[Change::Edit(ORACLE, from, to)], AUDIT);
            assert!(found.is_empty(), "{to}: {found:#?}");
        }
    }

    #[test]
    fn only_the_audit_executable_links_the_lean_interpreter() {
        let files = package();
        let base = files.get(PROOFS.lakefile).expect("proof package");
        let audit =
            "[[lean_exe]]\nname = \"jlreq-audit\"\nroot = \"Audit\"\nsupportInterpreter = true\n";
        let accepted = format!("{base}{audit}");
        let findings = lakefile_findings(&PROOFS, &accepted);
        assert!(findings.is_empty(), "{findings:?}");
        for invalid in [
            audit.replace("jlreq-audit", "jlreq-oracle"),
            audit.replace("Audit", "Oracle"),
            audit.replace(" = true", " = false"),
            audit.replace("supportInterpreter = true\n", ""),
            audit.replace("supportInterpreter", "[[lean_exe]]\nsupportInterpreter"),
        ] {
            let rejected = format!("{base}{invalid}");
            assert!(
                !lakefile_findings(&PROOFS, &rejected).is_empty(),
                "{invalid}"
            );
        }
        let canary = files.get(CANARY.lakefile).expect("canary package");
        assert_ne!(
            lakefile_findings(&CANARY, &format!("{canary}{audit}")),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_lake_file_sets_only_the_keys_it_may_and_exactly_four_options() {
        let findings = lakefile_findings(
            &PROOFS,
            "buildDir = \"elsewhere\"\nmoreLeanArgs = [\"-DmaxRecDepth=9\"]\n[leanOptions]\nautoImplicit = true\n[[require]]\nname = \"mathlib\"\n[[lean_lib]]\nname = \"Jlreq\"\nleanOptions = { warningAsError = false }\n[[lean_exe]]\nname = \"x\"\nroot = \"X\"\nweakLeanArgs = [\"-DautoImplicit=true\"]\n",
        );
        let expectations = [
            "`moreLeanArgs = [\"-DmaxRecDepth=9\"]` sets a key of the package other than [\"name\", \"version\", \"defaultTargets\", \"buildDir\"]",
            "`[[require]]` opens a table the Lake file does not have",
            "`leanOptions = { warningAsError = false }` sets a key under `[[lean_lib]]` other than [\"name\"]",
            "`weakLeanArgs = [\"-DautoImplicit=true\"]` sets a key under `[[lean_exe]]` other than [\"name\", \"root\"]",
            "does not say `buildDir = \"../../target/lean\"`",
            "`[leanOptions]` sets {\"autoImplicit = true\"}",
        ];
        assert_eq!(findings.len(), expectations.len(), "{findings:#?}");
        for (finding, expected) in findings.iter().zip(expectations) {
            assert!(finding.contains(expected), "{finding}");
        }
    }

    #[test]
    fn the_canary_lake_file_differs_from_the_proofs_only_where_its_form_says() {
        let canary = "name = \"jlreq_canary\"\nbuildDir = \"../../target/lean-canary\"\n[leanOptions]\nautoImplicit = false\nrelaxedAutoImplicit = false\nlinter.missingDocs = true\nwarningAsError = false\n[[lean_lib]]\nname = \"Canary\"\n";
        assert_eq!(lakefile_findings(&CANARY, canary), Vec::<String>::new());
        let as_proofs = lakefile_findings(&PROOFS, canary);
        let expectations = [
            "proofs/lean/lakefile.toml: does not say `buildDir = \"../../target/lean\"`",
            "\"warningAsError = false\"}, and the package is elaborated under exactly [\"autoImplicit = false\", \"relaxedAutoImplicit = false\", \"linter.missingDocs = true\", \"warningAsError = true\"]",
        ];
        assert_eq!(as_proofs.len(), expectations.len(), "{as_proofs:#?}");
        for (finding, expected) in as_proofs.iter().zip(expectations) {
            assert!(finding.contains(expected), "{finding}");
        }
    }

    #[test]
    fn center_proofs_reject_changes_to_the_selected_production_expressions() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        let growth = "crates/jlreq-core/src/pipeline/adjustment/center_growth.rs";
        let placement = "crates/jlreq-core/src/pipeline/placement.rs";
        let axis = "crates/jlreq-core/src/axis.rs";
        for (path, before, after) in [
            (growth, ".min(self.gap)", ".max(self.gap)"),
            (growth, "need <= 0", "need < 0"),
            (
                growth,
                "gap < WideExtent::zero()",
                "gap <= WideExtent::zero()",
            ),
            (growth, "half.clamped_add(half)", "half.clamped_sub(half)"),
            (
                growth,
                "PARITY_INCREMENT: i64 = 1",
                "PARITY_INCREMENT: i64 = 2",
            ),
            (
                placement,
                "TabAlignment::Center => extent.half_trunc()",
                "TabAlignment::Center => extent",
            ),
            (
                placement,
                ".extent_to(target.retreated_by",
                ".extent_to(target.advanced_by",
            ),
            (placement, ".advanced_by(tail)", ".retreated_by(tail)"),
            (
                axis,
                "HALVES_PER_WHOLE: i64 = 2",
                "HALVES_PER_WHOLE: i64 = 3",
            ),
        ] {
            let original = tree.text(path).expect("production module").to_owned();
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), original.replace(before, after));
            assert!(
                super::Projection::NativeCenter
                    .finding(&tree, &catalogue)
                    .is_some(),
                "accepted {after} in {path}"
            );
            tree.texts.insert(path.to_owned(), original);
        }
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn center_proofs_reject_changes_to_the_capacity_fold_and_candidate_width() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        let plan = "crates/jlreq-core/src/pipeline/adjustment/expansion_plan.rs";
        let composition = "crates/jlreq-core/src/pipeline/composition.rs";
        assert!(errors.is_empty(), "{errors:?}");
        super::center::check(&tree, &catalogue).expect("unaltered center calculation");
        for (path, before, after) in [
            (plan, "sum.clamped_add", "sum.clamped_sub"),
            (plan, "boundary, *site,", "0, *site,"),
            (
                plan,
                "suffix_capacity >= spacing",
                "suffix_capacity > spacing",
            ),
            (plan, ".min(prefix.capacity())", ".max(prefix.capacity())"),
            (
                plan,
                "FIRST_RESIDUAL_STAGE: u8 = 2",
                "FIRST_RESIDUAL_STAGE: u8 = 1",
            ),
            (
                composition,
                "if !complete {\n        i64::MAX",
                "if complete {\n        i64::MAX",
            ),
            (
                composition,
                "fit.need < 0 || actual_width > fit.available",
                "fit.need < 0 && actual_width > fit.available",
            ),
        ] {
            let original = tree.text(path).expect("production module").to_owned();
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), original.replace(before, after));
            assert!(
                super::center::check(&tree, &catalogue).is_err(),
                "accepted {after} in {path}"
            );
            tree.texts.insert(path.to_owned(), original);
        }
    }

    fn requires_theorem(projection: super::Projection, name: &str) {
        let root = workspace_root().expect("workspace");
        let tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let mut catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(projection.finding(&tree, &catalogue).is_none());
        catalogue.retain(|entry| entry.name != name);
        assert!(projection.finding(&tree, &catalogue).is_some(), "{name}");
    }

    #[test]
    fn layout_projections_require_the_declared_theorems_and_witnesses() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        for (path, name) in [
            ("proofs/lean/Jlreq/Search.lean", "backtrack_partition"),
            (
                "proofs/lean/Jlreq/Wire/LineSearch.lean",
                "line_search_minimum",
            ),
            (
                "proofs/lean/Jlreq/Wire/LineSearch.lean",
                "line_search_attained_witness",
            ),
        ] {
            let original = tree.text(path).expect("theorem source").to_owned();
            let declaration = format!("theorem {name} ");
            let hidden = original.replace(&declaration, "theorem unrelated ");
            assert_ne!(hidden, original, "{name}");
            tree.texts.insert(path.to_owned(), hidden);
            let problems = super::Projection::findings(&tree, &catalogue, |projection| {
                matches!(
                    projection,
                    super::Projection::Search | super::Projection::Wire
                )
            });
            assert!(
                problems.iter().any(|problem| problem.contains(name)),
                "an absent {name} escaped the source checks with {problems:?}"
            );
            tree.texts.insert(path.to_owned(), original);
        }
    }

    #[test]
    fn backtrack_offsets_partition_the_original_indices() {
        requires_theorem(super::Projection::Search, "Jlreq.Search.backtrack_offsets");
    }

    #[test]
    fn search_requires_a_byte_partition_for_every_recovered_path() {
        requires_theorem(
            super::Projection::Search,
            "Jlreq.Search.backtrack_partition",
        );
    }

    fn search_price_rejects(changes: &[(&str, &str, &str)]) {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("production sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::search::check(&tree, &list).expect("original width calculation");
        for &(path, before, after) in changes {
            let original = tree.text(path).expect("production module").to_owned();
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), original.replace(before, after));
            assert!(super::search::check(&tree, &list).is_err());
            tree.texts.insert(path.to_owned(), original);
        }
    }

    #[test]
    fn the_pruning_proof_uses_the_measured_prefix_and_its_reserve() {
        let search = "crates/jlreq-core/src/pipeline/search.rs";
        let composer = "crates/jlreq-core/src/pipeline/composition.rs";
        let model = "proofs/lean/Jlreq/Search.lean";
        search_price_rejects(&[
            (search, "self.own.min(net)", "self.own"),
            (
                search,
                "i64::from(i32::MAX).checked_mul(3)",
                "i64::from(i32::MAX).checked_mul(2)",
            ),
            (
                search,
                "prepared.minimum_prefix.get(end).is_none()",
                "false",
            ),
            (composer, "step.minimum(through)", "step.minimum(natural)"),
            (
                composer,
                "self.prepared.minimum_prefix.clear();",
                "self.prepared.minimum_prefix.push(0);",
            ),
            (model, "if x.omitted then 0", "if x.omitted then x.own"),
            (model, "min x.own (x.natural - x.capacity)", "x.own"),
            (
                model,
                "(prior ++ earlier) shared stepMinimum\n  else 0",
                "prior earlier stepMinimum\n  else 0",
            ),
            (model, "total - price x", "total"),
            (
                model,
                "min (prior.map price).sum",
                "max (prior.map price).sum",
            ),
            (model, "last.gap - last.limit", "last.gap + last.limit"),
        ]);
        requires_theorem(
            super::Projection::Search,
            "Jlreq.Search.earlier_starts_lose",
        );
    }

    #[test]
    fn the_pruning_proof_uses_the_actual_line_measurement() {
        let search = "crates/jlreq-core/src/pipeline/search.rs";
        search_price_rejects(&[
            (
                search,
                "clamped_wide_difference(total, last_natural)",
                "total",
            ),
            (
                search,
                "extent = clamped_wide_difference(extent, head)",
                "extent = 0",
            ),
            (search, ".line_head_reduction", ".line_end_reduction"),
            (
                search,
                "internal_capacity.max(0)",
                "internal_capacity.max(1)",
            ),
            (search, "need.min(capacity)", "need"),
            (
                search,
                "}, end, reduced, available)",
                "}, start, reduced, available)",
            ),
        ]);
    }

    #[test]
    fn the_pruning_proof_uses_the_terminal_gap_and_hanging_limit() {
        let path = "crates/jlreq-core/src/pipeline/adjustment.rs";
        search_price_rejects(&[
            (
                path,
                "let current = line_end_space_after(paragraph, style, ordinal);",
                "let current = i32::MAX;",
            ),
            (path, "clamped_metric_difference(current, floor)", "current"),
            (
                path,
                "clamped_wide_difference(occupied, available)",
                "occupied",
            ),
            (
                path,
                "i64::from(effective_cluster_body_advance(paragraph, ordinal)).max(0)",
                "i64::MAX",
            ),
            (
                path,
                "if site.capacity > 0_i32 && site.stage != 0",
                "if site.stage != 0",
            ),
        ]);
    }

    #[test]
    fn search_rejects_reversed_ties_unsafe_pruning_and_widow_replacement() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        let search = "crates/jlreq-core/src/pipeline/search.rs";
        let composition = "crates/jlreq-core/src/pipeline/composition.rs";
        let cost = "crates/jlreq-core/src/trace.rs";
        let rejects = |source: &Tree| {
            super::Projection::Search
                .finding(source, &catalogue)
                .is_some()
        };
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!rejects(&tree));
        for (path, before, after) in [
            (
                search,
                "(cost, start) < (current.cost, current.previous)",
                "(cost, start) > (current.cost, current.previous)",
            ),
            (search, "(cost, start) <", "(cost, start) <="),
            (search, " > best_cost.overrun", " >= best_cost.overrun"),
            (
                search,
                "clamped_wide_difference(available, minimum_width)",
                "clamped_wide_difference(minimum_width, available)",
            ),
            (
                "crates/jlreq-core/src/arith.rs",
                "clamped_wide_difference(left: i64, right: i64) -> i64 {\n    left.saturating_sub(right)",
                "clamped_wide_difference(left: i64, right: i64) -> i64 {\n    left.wrapping_sub(right)",
            ),
            (cost, "pub overrun: u64,", "pub overrun: u32,"),
            (
                composition,
                "self.chosen.len() == natural.len() &&",
                "self.chosen.len() == natural.len() ||",
            ),
            (
                composition,
                "bought_clusters >= usize::from(minimum)",
                "bought_clusters > usize::from(minimum)",
            ),
            (
                composition,
                "if natural_clusters >= usize::from(minimum)",
                "if natural_clusters > usize::from(minimum)",
            ),
            (
                composition,
                "last.checked_sub(first)",
                "first.checked_sub(last)",
            ),
            (composition, "if bought {", "if !bought {"),
        ] {
            let original = tree.text(path).expect("production module").to_owned();
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), original.replace(before, after));
            assert!(rejects(&tree), "accepted {after} in {path}");
            tree.texts.insert(path.to_owned(), original);
        }
    }

    const WRAPPING: &str = "crates/jlreq-core/src/region/page_plan/wrapping.rs";
    const INLINE_HEADING: &str = "crates/jlreq-core/src/region/page_plan/inline_heading.rs";
    const GRID: &str = "crates/jlreq-core/src/region/grid.rs";
    const NOTES: &str = "crates/jlreq-core/src/region/grid/footnotes.rs";
    const RESERVATIONS: &str = "crates/jlreq-core/src/region/page_plan/footnotes.rs";
    const ELEMENTS: &str = "crates/jlreq-core/src/region/grid/cursor/elements.rs";

    const TABLE: &str = "crates/jlreq-core/src/region/grid/cursor/table.rs";

    const FIGURE: &str = "crates/jlreq-core/src/region/grid/illustration.rs";
    const AXIS: &str = "crates/jlreq-core/src/axis.rs";
    const MODEL: &str = "proofs/lean/Jlreq/PageGrid.lean";
    const CURSOR: &str = "crates/jlreq-core/src/region/grid/cursor.rs";
    const GRID_REWRITES: &[(&str, &str, &str)] = &[
        (CURSOR, "cursor.ordinal % 2 == 1", "cursor.ordinal % 2 == 0"),
        (
            CURSOR,
            "cursor.grid.columns == 1",
            "cursor.grid.columns >= 1",
        ),
        (CURSOR, "!self.move_even", "self.move_even"),
        (CURSOR, "self.span < remaining", "self.span <= remaining"),
        (
            CURSOR,
            "free.checked_sub(grid.line_gap)?.checked_sub(*line)",
            "free.checked_sub(*line)",
        ),
        (
            CURSOR,
            "free.checked_sub(free.half_rounded_up())",
            "Some(free.half_rounded_up())",
        ),
        (
            MODEL,
            "else !moveEven && columns == 1",
            "else moveEven && columns == 1",
        ),
        (MODEL, "room - first - gap", "room - first"),
        (
            GRID,
            "ordinal.checked_div(count)?.checked_add(1)?",
            "ordinal.checked_div(count)?",
        ),
        (GRID, "self.page.div_euclid(2)", "self.page.div_euclid(3)"),
        (
            GRID,
            "WritingMode::VerticalRl => page % 2 == 1",
            "WritingMode::VerticalRl => page % 2 == 0",
        ),
        (MODEL, "ordinal / columns + 1", "ordinal / columns"),
        (
            MODEL,
            "then decide (page % 2 = 1)",
            "then decide (page % 2 = 0)",
        ),
        (
            AXIS,
            "end.units.checked_sub(self.units)",
            "end.units.checked_add(self.units)",
        ),
        (
            AXIS,
            "coordinates: (block.units(), inline.units())",
            "coordinates: (inline.units(), block.units())",
        ),
        (
            GRID,
            "self.lines.checked_sub(1)?.checked_sub(line)?",
            "line",
        ),
        (
            GRID,
            "grid_origin(reversed, self.lines, self.line_gap)",
            "grid_origin(line, self.lines, self.line_gap)",
        ),
        (MODEL, "(lines - 1 - line) leading", "line leading"),
        (
            AXIS,
            "let intervals = count.checked_sub(1)?;",
            "let intervals = count;",
        ),
        (
            AXIS,
            "cells.checked_add(spaces)",
            "cells.checked_sub(spaces)",
        ),
        (
            GRID,
            "grid_span(self.columns, column_gap)",
            "grid_span(self.lines, column_gap)",
        ),
        (
            GRID,
            "WritingMode::VerticalRl => (block, inline)",
            "WritingMode::VerticalRl => (inline, block)",
        ),
        (
            GRID,
            "grid_span(characters, InlineExtent::zero())",
            "grid_span(lines, InlineExtent::zero())",
        ),
        (
            MODEL,
            "let block := span em lines lineGap",
            "let block := span em columns lineGap",
        ),
    ];

    #[test]
    fn page_grid_rejects_an_outer_gap_or_swapped_dimensions() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        super::page_grid::check(&tree).expect("production page grid");
        let rejects = |source: &Tree| {
            super::Projection::PageGrid
                .finding(source, &catalogue)
                .is_some()
        };
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!rejects(&tree));
        for &(path, before, after) in GRID_REWRITES {
            let original = tree.text(path).expect("production module").to_owned();
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), original.replace(before, after));
            assert!(rejects(&tree), "accepted {after} in {path}");
            tree.texts.insert(path.to_owned(), original);
        }
    }

    const BOUNDARY_REWRITES: &[(&str, &str, &str)] = &[
        (
            "crates/jlreq/src/engine/layout.rs",
            "pages.with_inline_heading(index, title)?",
            "pages.with_inline_heading(0, title)?",
        ),
        (
            "crates/jlreq/src/engine/layout.rs",
            "if let Some(title) = block.inline_heading() {",
            "if let Some(title) = block.heading() {",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "plan.with_inline_heading(index, title)",
            "plan.with_inline_heading(0, title)",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "self.shared || !self.wrapped.is_empty()",
            "self.shared && !self.wrapped.is_empty()",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "block.heading.is_none()",
            "block.heading.is_some()",
        ),
        (
            INLINE_HEADING,
            "rows == 2 && remaining == 2_i32",
            "rows == 2 && remaining == 3_i32",
        ),
        (
            INLINE_HEADING,
            "self.compact && rows == 2",
            "self.compact || rows == 2",
        ),
        (
            INLINE_HEADING,
            "self.spacing = Some((indent, line_gap));",
            "self.spacing = None;",
        ),
        (
            INLINE_HEADING,
            "shape.heading.slots(shape.rows, remaining)",
            "shape.heading.slots(shape.rows, 0)",
        ),
        (
            MODEL,
            "compact = true ∧ rows = 2 ∧ remaining = 2",
            "compact = true ∧ rows = 2 ∧ remaining = 3",
        ),
        (
            MODEL,
            "if count ≤ 6 then 1 else if count ≤ 20 then 2 else 3",
            "if count ≤ 6 then 1 else if count ≤ 21 then 2 else 3",
        ),
        (
            MODEL,
            "((em + 1) / 2 + title + em)",
            "((em + 1) / 2 + title)",
        ),
        (INLINE_HEADING, "..=6 => 1", "..=7 => 1"),
        (INLINE_HEADING, "7..=20 => 2", "7..=21 => 2"),
        (INLINE_HEADING, "count.div_ceil(rows)", "count / rows"),
        (
            INLINE_HEADING,
            "range.start.checked_add(per_row)?",
            "range.start",
        ),
        (INLINE_HEADING, "if rows == 1", "if rows == 2"),
        (INLINE_HEADING, "em.half_rounded_up()", "em"),
        (
            INLINE_HEADING,
            "self.cell.half_rounded_up().half_rounded_up()",
            "self.cell.half_rounded_up()",
        ),
        (
            INLINE_HEADING,
            "required.covering_cells(em, InlineExtent::zero())",
            "required.covering_cells(em, em)",
        ),
        (
            INLINE_HEADING,
            "(occupied < measure)",
            "(occupied <= measure)",
        ),
        (
            INLINE_HEADING,
            "rows.iter().map(|row| row.0).max()",
            "rows.iter().map(|row| row.0).min()",
        ),
        (
            CURSOR,
            "self.inset_line(at, depth, indent)",
            "self.inset_line(at, depth, InlineExtent::zero())",
        ),
        (
            CURSOR,
            "space = space.checked_sub(gap)?;",
            "space = space.checked_sub(room)?;",
        ),
        (
            MODEL,
            "reserved < measure ∧ reserved < 2 ^ 31",
            "reserved ≤ measure ∧ reserved < 2 ^ 31",
        ),
        (MODEL, "advance + gap.getD em", "advance + gap.getD 0"),
        (INLINE_HEADING, "prefix < measure", "prefix <= measure"),
        (
            INLINE_HEADING,
            "self.gap.unwrap_or(em)",
            "self.gap.unwrap_or(InlineExtent::zero())",
        ),
        (
            INLINE_HEADING,
            "advance.checked_add(",
            "advance.checked_sub(",
        ),
        (
            INLINE_HEADING,
            "InlineOffset::zero()",
            "line.inline_origin()",
        ),
        (INLINE_HEADING, "after: at,", "after: end,"),
        (
            INLINE_HEADING,
            "at.used, end.used, occupied",
            "at.used, at.used, occupied",
        ),
        (
            INLINE_HEADING,
            "body.is_none() || source(index) != body",
            "source(index) == body",
        ),
        (
            CURSOR,
            "space.checked_sub(space.half_rounded_up())?",
            "space.half_rounded_up()",
        ),
        (
            WRAPPING,
            "edges.end = measure.min(edges.end);",
            "edges.end = measure.max(edges.end);",
        ),
        (WRAPPING, "edges.start = prefix;", "edges.end = prefix;"),
        (
            "crates/jlreq/src/document/illustrations.rs",
            "matches!(image.0.item.flow, PictureFlow::Wrap { .. })",
            "!matches!(image.0.item.flow, PictureFlow::Wrap { .. })",
        ),
        (
            "crates/jlreq/src/document/illustrations.rs",
            "wrapped.get(image.index)?",
            "relative.get(image.index)?",
        ),
        (
            "crates/jlreq/src/document/illustrations.rs",
            "relative.get(image.index)?",
            "wrapped.get(image.index)?",
        ),
        (
            "crates/jlreq/src/document/illustrations.rs",
            "ordered.sort_by_key(Self::reference);",
            "ordered.reverse();",
        ),
        (
            "crates/jlreq/src/document/illustrations.rs",
            "let mut placed = vec![None; images.len()];",
            "let mut placed = vec![None; 1];",
        ),
        (
            "crates/jlreq/src/document/illustrations.rs",
            "pages.with_block_illustration(index, byte, placed)",
            "pages.with_block_illustration(0, byte, placed)",
        ),
        (
            "crates/jlreq/src/document/illustrations.rs",
            "Some(image.item.rule)",
            "None",
        ),
        (
            "crates/jlreq/src/engine/layout.rs",
            "pages = picture.item.register(pages, index, byte)?;",
            "pages = picture.item.register(pages, index, 1)?;",
        ),
        (
            "crates/jlreq/src/replay.rs",
            "field_i32(out, ImageField::Inside, inside);",
            "field_i32(out, ImageField::Inside, outside);",
        ),
        (
            "crates/jlreq/src/replay.rs",
            "image.with_weight(number(inside)?, number(outside)?)?",
            "image.with_weight(number(outside)?, number(inside)?)?",
        ),
        (
            "crates/jlreq/src/engine/layout/footnotes.rs",
            ".chain(state.illustrations.iter().map(|p| p.position))",
            ".chain(None)",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "let mut plates = result.relative_illustrations().iter().peekable();",
            "let mut plates = None;",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "pic.0.byte >= body.range().end",
            "pic.0.byte > body.range().end",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "plan.with_relative_illustration(*index, anchor.byte, *item)",
            "plan.with_relative_illustration(*index, 0, *item)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "entry.mark <= mark",
            "entry.mark < mark",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "start <= entry.mark",
            "start < entry.mark",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "entry.mark < range.start",
            "entry.mark <= range.start",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "entry.mark < range.end",
            "entry.mark <= range.end",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "binary_search_by_key(&byte",
            "binary_search_by_key(&0",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "picture.position(self.grid, room)",
            "picture.position(self.grid, BlockExtent::zero())",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "item.0, item.1, item.2",
            "item.0, item.1, BlockExtent::zero()",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "free.checked_sub(self.grid.line_gap())",
            "free.checked_add(self.grid.line_gap())",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "bottom.checked_sub(BlockOffset::zero().extent_to(edge))",
            "bottom.checked_add(BlockOffset::zero().extent_to(edge))",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/relative.rs",
            "self.relative_space(bottom, at.used)",
            "self.relative_space(bottom, 0)",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "check_paragraphs(&input)?;",
            "",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "position == crate::LabelPosition::ForeEdge",
            "position != crate::LabelPosition::ForeEdge",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "if vertical { height } else { width }",
            "if vertical { width } else { height }",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "options.language.clone_from(&body.language);",
            "",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "options.limits = body.limits;",
            "",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "if page.columns().is_empty()",
            "if !page.columns().is_empty()",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            ".running_head(number)",
            ".running_head(1)",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "&numerals, &number.to_string()",
            "&options, &number.to_string()",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            ".prints_number(number)\n                .then",
            ".narrow\n                .then",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            ".place_labels_around((state.options.writing_mode, number), sizes, adjacent)",
            ".place_labels_around((state.options.writing_mode, 1), sizes, adjacent)",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            ".zip(origins.page_number())",
            ".zip(origins.running_head())",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "let prior = local.call.diagnostics.len();",
            "let prior = 0;",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "state.call = local.call;",
            "",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "local.lines.len() != 1",
            "local.lines.len() == 1",
        ),
        (
            "crates/jlreq/src/engine/layout/labels.rs",
            "block_offset: block_offset(0)",
            "block_offset: block_offset(1)",
        ),
        (
            "crates/jlreq/src/pages.rs",
            "if page.is_multiple_of(2) {",
            "if !page.is_multiple_of(2) {",
        ),
        (
            "crates/jlreq/src/pages.rs",
            "labels = labels.with_narrow_pair();",
            "",
        ),
        (
            "crates/jlreq/src/pages.rs",
            "self.positions = (head, number);",
            "self.positions = (number, head);",
        ),
        (
            "crates/jlreq/src/pages.rs",
            "labels = labels.with_gap(gap);",
            "",
        ),
        (
            "crates/jlreq/src/engine/layout.rs",
            "self.finish_pages(&mut state)?",
            "Vec::new()",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "position == jlreq_core::LabelPosition::ForeEdge",
            "position != jlreq_core::LabelPosition::ForeEdge",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "label_json(text, size, point, header)",
            "label_json(text, size, point, footer)",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "number % 2 == 0 {",
            "number % 2 == 1 {",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "(*even_head, even)",
            "(*odd_head, even)",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "page.pointer(\"/columns/0/lines/0\")",
            "page.pointer(\"/columns/0/lines/1\")",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "grid.place_labels_around((mode, number), labels, adjacent)",
            "grid.place_labels_around((mode, 1), labels, adjacent)",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "(*odd_head, odd)",
            "(*odd_head, even)",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "head.zip(positions.running_head())",
            "head.zip(positions.page_number())",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "folio.zip(positions.page_number())",
            "folio.zip(positions.running_head())",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "label_json(&number.to_string(), size, point, footer)",
            "label_json(\"1\", size, point, footer)",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "input.grid.zip(input.labels.take())",
            "input.grid.zip(None)",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "label_leaf(leaf, (grid, mode), &plan)?",
            "None",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            ".and_then(|rows| rows.get(first))",
            " .and_then(|rows| rows.last())",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "self.narrow = true;",
            "self.narrow = false;",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            ".checked_add(labels.pair_gap(head)?)",
            ".checked_add(number.inline())",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "number_edge.checked_add(number.inline())? > head_edge",
            "number_edge.checked_add(number.inline())? >= head_edge",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "head_edge.checked_add(head.inline())? <= number_edge",
            "head_edge.checked_add(head.inline())? < number_edge",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "free.checked_sub(free.half_rounded_up())",
            "Some(free.half_rounded_up())",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "em.grid_span(4,",
            "em.grid_span(5,",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "em.grid_span(5,",
            "em.grid_span(4,",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "if gap < self.line_gap()",
            "if gap <= self.line_gap()",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "margin.left = false;",
            "margin.left = true;",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "InlineOffset::zero().advanced_by(end) > down",
            "InlineOffset::zero().advanced_by(end) >= down",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "margin.offsets(head, left)?",
            "margin.offsets(head, !left)?",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "em.half_rounded_up()\n        } else {\n            em",
            "em\n        } else {\n            em.half_rounded_up()",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "vertical && gap == em",
            "!vertical && gap == em",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "gap > em ||",
            "gap >= em ||",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "em.checked_add(em.half_rounded_up())",
            "Some(em)",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "if self.left { self.inset } else { opposite }",
            "if self.left { opposite } else { self.inset }",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "if opposite.is_negative()",
            "if opposite.is_positive()",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            ".checked_sub(self.inset)?",
            ".checked_sub(InlineExtent::zero())?",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            ".checked_sub(size.inline())?;\n        if opposite.is_negative()",
            ".checked_sub(InlineExtent::zero())?;\n        if opposite.is_negative()",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "self.block.checked_add(self.gap)?",
            "self.block.checked_sub(self.gap)?",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "edge.checked_add(size.block())?;",
            "edge.checked_add(BlockExtent::zero())?;",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            ".checked_sub(size.block())?",
            ".checked_sub(BlockExtent::zero())?",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            ".position(mode, ordinal, 0)?",
            ".position(mode, 0, 0)?",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "Inset::Automatic if !vertical",
            "Inset::Automatic if vertical",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "margins.horizontal(head, labels.head_position.top())",
            "margins.horizontal(head, !labels.head_position.top())",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "self.horizontal(number, labels.number_position.top())",
            "self.horizontal(number, !labels.number_position.top())",
        ),
        (
            "crates/jlreq-core/src/region/grid/labels.rs",
            "labels.head.is_none() && labels.number.is_none()",
            "labels.head.is_none() || labels.number.is_none()",
        ),
        (
            AXIS,
            "self.units.checked_add(other.units).map(Self::from_units)",
            "self.units.checked_sub(other.units).map(Self::from_units)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            ".min_by_key(|(id, _)| *id)",
            ".max_by_key(|(id, _)| *id)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "(table.mark.1, table.id)",
            "(table.id, table.mark.1)",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "part.trailing_rule()",
            "part.leading_rule()",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "\"rows\":[range.start,range.end]",
            "\"rows\":[range.start,range.start]",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "part.has_header()",
            "part.has_caption()",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "\"caption\":part.has_caption()",
            "\"caption\":false",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "\"leading_rule\":part.leading_rule()",
            "\"leading_rule\":false",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "plan.with_table(index, table.mark.byte, table.into())",
            "plan.with_table(0, table.mark.byte, table.into())",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "while let Some(entry) = parts.next()",
            "if let Some(entry) = parts.next()",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "let next = parts.peek().map(|later| later.item.position());",
            "let next = None;",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "self.positions.push(current);\n            previous = Some(current);",
            "self.positions.push(current);\n            previous = None;",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "!body.range().contains(&table.mark.byte)",
            "body.range().contains(&table.mark.byte)",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "if tables.next().is_some()",
            "if tables.next().is_none()",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            ".get(registration)",
            ".get(0)",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "self.notes.sort_by_key(|f| (f.anchor, f.note.byte));",
            "self.notes.sort_by_key(|f| (f.note.byte, f.anchor));",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            ".get(mark.target)",
            ".get(mark.id)",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            ".chunk_by(|a, b| a.note.id == b.note.id)",
            ".chunk_by(|a, b| a.note.id != b.note.id)",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            ".with_footnote(first.anchor, first.note.byte, &sizes)",
            ".with_footnote(first.anchor, 0, &sizes)",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            ".map(|part| part.size)",
            ".map(|part| (part.size.0, BlockExtent::zero()))",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "offsets.push(i);",
            "offsets.push(0);",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "if global != parts.len()",
            "if global == parts.len()",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "if parts.len() != self.notes.len()",
            "if parts.len() == self.notes.len()",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "ordered.sort_by_key(|(at, _)| (at.page(), at.column()));",
            "ordered.sort_by_key(|(at, _)| (at.column(), at.page()));",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "plan = notes.reserve_notes(plan)?;",
            "plan = plan.clone();",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "notes.output_notes(grid, results, &mut out)?;",
            "drop(grid);",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "plan.with_heading(index, title)",
            "plan.with_heading(0, title)",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "let mut composer = jlreq_core::Composer::new();",
            "let mut composer = missing();",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "composer.unplaced_paragraph().unwrap_or(0)",
            "0",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "block.heading.is_some() && *error == jlreq_core::PageError::NoPlacement",
            "block.heading.is_none() && *error == jlreq_core::PageError::NoPlacement",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "out.push(input, block, result)?;",
            "drop(result);",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "&& block.heading.is_none()",
            "&& block.heading.is_some()",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            "results.len() != input.blocks.len()",
            "results.len() == input.blocks.len()",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "|_| !input.blocks.is_empty()",
            "|_| input.blocks.is_empty()",
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            "return footnotes::paginate(&input, geometry);",
            "return text_response(input, Some(geometry));",
        ),
        (
            "crates/jlreq-conformance/src/footnotes.rs",
            ".partition(|i| input.figures.get(*i).is_some_and(|f| f.2.is_some()))",
            ".partition(|i| input.figures.get(*i).is_some_and(|f| f.2.is_none()))",
        ),
        (
            "crates/jlreq-core/src/region/grid/cursor.rs",
            "if row < prior || start.mode == WritingMode::VerticalRl {",
            "if row < prior || start.mode != WritingMode::VerticalRl {",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "if self.grid.columns() == 1_i32",
            "if self.grid.columns() == 2_i32",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "(self.orphan, self.widow) != (1, 1)",
            "(self.orphan, self.widow) == (1, 1)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "|| !self.tables.is_empty()",
            "|| self.tables.is_empty()",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "|| !self.notes.is_empty()",
            "|| self.notes.is_empty()",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "|| !self.bands.is_empty()",
            "|| self.bands.is_empty()",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "|| !self.illustrations.is_empty()",
            "|| self.illustrations.is_empty()",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "blocks.get_mut(start..index)?",
            "blocks.get_mut(0..index)?",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "start = index.checked_add(1)?",
            "start = index.checked_add(0)?",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "self.close_run(blocks.get_mut(start..)?, protected)",
            "self.close_run(blocks.get_mut(0..)?, protected)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "block.max_reserved > block_extent(self.grid.em())",
            "block.max_reserved >= block_extent(self.grid.em())",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            ".closing_line(index, count)?",
            ".closing_line(0, count)?",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "keep_blanks: false,",
            "keep_blanks: true,",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "self.keep_blanks = true;",
            "self.keep_blanks = false;",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "start == last || (empty && !self.keep_blanks)",
            "start != last || (empty && !self.keep_blanks)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "empty && !self.keep_blanks",
            "empty && self.keep_blanks",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "self.orphan = lines;",
            "self.widow = lines;",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "self.widow = lines;",
            "self.orphan = lines;",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "slack.checked_add(self.orphan_cost(lines))",
            "slack.checked_add(self.orphan_cost(0))",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "lines != 0 && lines < usize::from(self.orphan)",
            "lines == 0 && lines < usize::from(self.orphan)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "lines != 0 && lines < usize::from(self.orphan)",
            "lines != 0 && lines <= usize::from(self.orphan)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "n.checked_mul(BREAK_PENALTY)",
            "n.checked_add(BREAK_PENALTY)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "self.widow\n    }",
            "self.orphan\n    }",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "at.used.checked_add(count)?",
            "at.used.checked_add(1)?",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "if used > self.grid.lines_per_column()",
            "if used >= self.grid.lines_per_column()",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "depth.covering_cells(block_extent(self.grid.em()), self.grid.line_gap())?",
            "depth.covering_cells(depth, self.grid.line_gap())?",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "band.slots.start < used && at.used < band.slots.end",
            "band.slots.start <= used && at.used <= band.slots.end",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "measure.min(band.measure)",
            "measure.max(band.measure)",
        ),
        (
            "crates/jlreq/src/units.rs",
            "metric_quotient(metric_product(value, inline), block)",
            "metric_quotient(metric_product(0, inline), block)",
        ),
        (
            "crates/jlreq/src/units.rs",
            "checked_mul(i64::from(raw_inline_extent(inline)))",
            "checked_add(i64::from(raw_inline_extent(inline)))",
        ),
        (
            "crates/jlreq/src/units.rs",
            "checked_div(i64::from(raw_block_extent(block)))",
            "checked_mul(i64::from(raw_block_extent(block)))",
        ),
        (
            "crates/jlreq/src/units.rs",
            "Err(_) if scaled.is_negative() => i32::MIN",
            "Err(_) if scaled.is_negative() => i32::MAX",
        ),
        (
            "crates/jlreq/src/engine/preparation.rs",
            "crate::units::scaled_metric(value, self.inline, self.block)",
            "value",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "t.mark <= mark",
            "t.mark < mark",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "t.mark < range.start",
            "t.mark <= range.start",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "t.mark < range.end",
            "t.mark <= range.end",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "Some(space) => space.checked_sub(grid.line_gap())?",
            "Some(space) => space",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "row = part.rows().end;",
            "row = part.rows().start;",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "self.after = next;",
            "self.after = self.after;",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "self.remaining = None;",
            "self.remaining = self.remaining;",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "if row < source.rows.len()",
            "if row > source.rows.len()",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "self.parts.push((source.id, part))",
            "self.parts.push((0, part))",
        ),
        (
            "crates/jlreq-core/src/region/page_plan/tables.rs",
            "table.rows.iter().any(|&row| row > limit)",
            "table.rows.iter().any(|&row| row >= limit)",
        ),
        (
            "crates/jlreq/src/engine/layout/footnotes.rs",
            "matches!(r.source, Source::Margin(..))",
            "!matches!(r.source, Source::Margin(..))",
        ),
        (
            "crates/jlreq/src/engine/layout/footnotes.rs",
            "note.lines.iter().any(Option::is_some)",
            "note.lines.iter().any(Option::is_none)",
        ),
        (
            "crates/jlreq/src/engine/layout.rs",
            "source_order.extend(0..self.lines.len());",
            "source_order.extend(1..self.lines.len());",
        ),
        (
            "crates/jlreq/src/engine/layout.rs",
            "self.lines.get(i).map(|l| l.range.start)",
            "self.lines.get(i).map(|l| l.range.end)",
        ),
        (
            "crates/jlreq/src/engine/layout.rs",
            "row.index = index;",
            "row.index = logical;",
        ),
        (
            "crates/jlreq/src/pages.rs",
            "fragment.column == at.column()",
            "fragment.column != at.column()",
        ),
        (
            "crates/jlreq/src/pages.rs",
            "fragment.next = Some(next);",
            "fragment.next = None;",
        ),
        (
            "crates/jlreq/src/pages.rs",
            "previous: *previous,",
            "previous: None,",
        ),
        (
            "crates/jlreq/src/result.rs",
            "is_some_and(|line| line.range.start <= offset)",
            "is_some_and(|line| line.range.start < offset)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "lines != 0 && lines < usize::from(self.orphan)",
            "lines != 0 && lines <= usize::from(self.orphan)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "slack.checked_add(self.orphan_cost(lines))",
            "Some(slack)",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "n.checked_mul(BREAK_PENALTY)",
            "Some(BREAK_PENALTY)",
        ),
        (RESERVATIONS, "n.mark <= mark", "n.mark < mark"),
        (
            RESERVATIONS,
            "let start = self.notes.partition_point(|n| n.mark < range.start)",
            "let start = self.notes.partition_point(|n| n.mark <= range.start)",
        ),
        (
            RESERVATIONS,
            "let note = self.notes.partition_point(|n| n.mark < range.start)",
            "let note = self.notes.partition_point(|n| n.mark <= range.start)",
        ),
        (
            RESERVATIONS,
            ".take_while(|(_, n)| n.mark < range.end)",
            ".take_while(|(_, n)| n.mark <= range.end)",
        ),
        (
            RESERVATIONS,
            "let stop = self.notes.partition_point(|n| n.mark < range.end)",
            "let stop = self.notes.partition_point(|n| n.mark <= range.end)",
        ),
        (
            RESERVATIONS,
            "self.above_notes(out.at, Some(left), false)",
            "self.above_notes(out.at, Some(left), true)",
        ),
        (
            RESERVATIONS,
            ".take(before, out.remaining.is_none())",
            ".take(before, true)",
        ),
        (
            RESERVATIONS,
            "out.remaining = None;",
            "out.remaining = Some(full);",
        ),
        (RESERVATIONS, "out.at = next;", "out.at = out.at;"),
        (
            RESERVATIONS,
            "Some(space) => space.checked_sub(self.grid.line_gap())",
            "Some(space) => Some(space)",
        ),
        (RESERVATIONS, "occupied == edge", "occupied != edge"),
        (
            RESERVATIONS,
            "a.ordinal == b.ordinal",
            "a.ordinal != b.ordinal",
        ),
        (RESERVATIONS, "index: address.row,", "index: 0,"),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "cursor.heading(heading, depths)?",
            "cursor.heading(heading, &[])?",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "after.used.checked_sub(heading.line_span())?",
            "after.used.checked_add(heading.line_span())?",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "self.fit(at, reservation)?",
            "self.fit(start, reservation)?",
        ),
        (
            "crates/jlreq-core/src/region/page_plan.rs",
            "at.used < self.grid.lines_per_column()",
            "at.used <= self.grid.lines_per_column()",
        ),
        (CURSOR, "slot: at.used,", "slot: 0,"),
        (CURSOR, "used: self.slot,", "used: 0,"),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "x.checked_add(em)",
            "x.checked_sub(em)",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "Translation::between(self.origin.y, y)?",
            "Translation::between(self.origin.x, y)?",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "dy: i64::from(y)",
            "dy: i64::from(x)",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "dx: i64::from(x)",
            "dx: i64::from(y)",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            ".checked_sub(i64::from(from.raw()))",
            ".checked_add(i64::from(from.raw()))",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "i64::from(value).checked_add(delta)",
            "i64::from(value).checked_sub(delta)",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "glyph.x, delta.dx",
            "glyph.x, delta.dy",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "glyph.y, delta.dy",
            "glyph.x, delta.dy",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "gap.cell.bounds = delta.rect(gap.cell.bounds)?;",
            "",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "self.origin = delta.point(self.origin)?;",
            "",
        ),
        (
            "crates/jlreq/src/result/page_geometry.rs",
            "Self::hit_bounds_for(&self.glyphs)",
            "None",
        ),
        (
            WRAPPING,
            "let offset = (paragraph_index, byte);",
            "let offset = (0, byte);",
        ),
        (
            WRAPPING,
            "source(*block).is_some_and",
            "source(0).is_some_and",
        ),
        (WRAPPING, "*anchor <= offset", "*anchor < offset"),
        (WRAPPING, "*offset < range.start", "*offset <= range.start"),
        (WRAPPING, "*offset < range.end", "*offset <= range.end"),
        (
            WRAPPING,
            "self.first < after && used < self.end",
            "self.first <= after && used < self.end",
        ),
        (WRAPPING, "self.end > after", "self.end >= after"),
        (
            WRAPPING,
            "if end > self.grid.lines_per_column() {",
            "if end >= self.grid.lines_per_column() {",
        ),
        (WRAPPING, "first = end;", "first = 0;"),
        (
            WRAPPING,
            "active.extend_from_slice(&released)",
            "active.clear()",
        ),
        (WRAPPING, "at.used = band.end", "at.used = band.first"),
        (
            WRAPPING,
            "band.remains(after.used)",
            "band.remains(at.used)",
        ),
        (WRAPPING, "edges.end.min(measure)", "edges.end.max(measure)"),
        (
            WRAPPING,
            "edges.start.max(grid.line_extent().checked_sub(measure)?)",
            "edges.start.min(grid.line_extent().checked_sub(measure)?)",
        ),
        (
            MODEL,
            "¬ anchor < first ∧ anchor < after",
            "¬ anchor < first ∧ anchor ≤ after",
        ),
        (
            MODEL,
            "first < stop ∧ used < after",
            "first ≤ stop ∧ used < after",
        ),
        (
            FIGURE,
            "self.wrap_with(grid, inline_extent(grid.em), 9)",
            "self.wrap_with(grid, inline_extent(grid.em), 10)",
        ),
        (FIGURE, "if gap.is_negative()", "if !gap.is_negative()"),
        (
            FIGURE,
            "cell.grid_span(least, InlineExtent::zero())?",
            "cell.grid_span(1, InlineExtent::zero())?",
        ),
        (
            FIGURE,
            "room.checked_sub(gap)?.whole_cells(cell)?",
            "room.whole_cells(cell)?",
        ),
        (FIGURE, "measure < lower", "measure <= lower"),
        (
            FIGURE,
            "measure.weighted(4)? <= grid.line_extent.weighted(1)?",
            "measure.weighted(4)? < grid.line_extent.weighted(1)?",
        ),
        (
            FIGURE,
            "Some((measure, room.checked_sub(measure)?))",
            "Some((measure, gap))",
        ),
        (
            MODEL,
            "text < least * cell ∨ 4 * text ≤ width",
            "text ≤ least * cell ∨ 4 * text ≤ width",
        ),
        (
            ELEMENTS,
            "self.trailing.iter().enumerate().rev()",
            "self.trailing.iter().enumerate()",
        ),
        (
            ELEMENTS,
            "BlockOffset::zero().extent_to(before) > limit",
            "BlockOffset::zero().extent_to(before) >= limit",
        ),
        (
            ELEMENTS,
            "self.trailing.split_off(first)",
            "self.trailing.split_off(0)",
        ),
        (
            ELEMENTS,
            "self.rows.len().checked_sub(moved.len())?",
            "self.rows.len()",
        ),
        (
            ELEMENTS,
            "for (source, _, depth) in moved",
            "for (source, _, depth) in moved.into_iter().rev()",
        ),
        (
            ELEMENTS,
            "return self.displace(index, item);",
            "return Some(());",
        ),
        (
            ELEMENTS,
            "let limit = self.edge()?.checked_sub(item.size().block())?;",
            "let limit = self.remaining.checked_sub(item.size().block())?;",
        ),
        (
            ELEMENTS,
            "self.trailing.push((index, self.cursor.slot, depth))",
            "self.trailing.push((index, last, depth))",
        ),
        (
            ELEMENTS,
            "self.insert_figure(index, item, IllustrationPosition::ColumnFoot)?",
            "self.insert_figure(index, item, IllustrationPosition::NextColumn)?",
        ),
        (
            MODEL,
            "decide (start + depth ≤ edge)",
            "decide (start + depth < edge)",
        ),
        (ELEMENTS, "if has_notes", "if !has_notes"),
        (
            ELEMENTS,
            "note.take(self.remaining, self.notes.is_empty())?",
            "note.take(self.remaining, true)?",
        ),
        (
            ELEMENTS,
            "self.used(self.cursor.slot)? <= leading",
            "self.used(self.cursor.slot)? < leading",
        ),
        (
            ELEMENTS,
            "table.fragment(self.cursor, start, self.edge()?)",
            "table.fragment(self.cursor, start, self.remaining)",
        ),
        (
            ELEMENTS,
            "self.used(next.slot)? >= self.edge()?",
            "self.used(next.slot)? > self.edge()?",
        ),
        (
            ELEMENTS,
            "self.used(last)? <= self.edge()?",
            "self.used(last)? < self.edge()?",
        ),
        (
            TABLE,
            "cursor.table_room(gap, bottom)?",
            "cursor.table_room(gap, grid.size.block())?",
        ),
        (
            TABLE,
            "let edge = bottom.checked_sub(room)?",
            "let edge = grid.size.block().checked_sub(room)?",
        ),
        (
            MODEL,
            "if notes then (free : Int) - gap else free",
            "if notes then (free : Int) + gap else free",
        ),
        (
            MODEL,
            "(used : Int) ≤ bodyLimit",
            "(used : Int) < bodyLimit",
        ),
        (TABLE, "page % 2 == 0", "page % 2 == 1"),
        (TABLE, "first || self.repeat", "!first || self.repeat"),
        (TABLE, "self.inline <= limit", "self.inline < limit"),
        (
            TABLE,
            "free = reserve(free, self.caption)?",
            "free = reserve(free, self.header)?",
        ),
        (
            TABLE,
            "free = reserve(free, self.header)?",
            "free = reserve(free, &[])?",
        ),
        (TABLE, "if row > free", "if row >= free"),
        (TABLE, "count != 0", "count == 0"),
        (
            TABLE,
            "self.both || end == self.rows.len()",
            "self.both && end == self.rows.len()",
        ),
        (TABLE, "start = part.rows.end", "start = part.rows.start"),
        (
            TABLE,
            "let caption = start == 0",
            "let caption = start != 0",
        ),
        (
            TABLE,
            "self.gap.unwrap_or(grid.line_gap)",
            "self.gap.unwrap_or(BlockExtent::zero())",
        ),
        (
            MODEL,
            "first || every || !vertical",
            "first || every || vertical",
        ),
        (MODEL, "if row > room then 0", "if row >= room then 0"),
        (
            AXIS,
            "last.checked_div(step)?.checked_add(1)?",
            "last.checked_div(step)?.checked_add(2)?",
        ),
        (
            AXIS,
            "i64::from(self.units).checked_add(spacing)?.checked_sub(1)?",
            "i64::from(self.units).checked_add(spacing)?.checked_sub(0)?",
        ),
        (
            MODEL,
            "(depth + gap - 1) / (em + gap) + 1",
            "(depth + gap - 1) / (em + gap) + 2",
        ),
        (
            FIGURE,
            "anchor.checked_add(1)?.max(lower)",
            "anchor.checked_add(2)?.max(lower)",
        ),
        (
            FIGURE,
            "next.checked_sub(slots)? >= lower",
            "next.checked_sub(slots)? > lower",
        ),
        (
            FIGURE,
            "end: first.checked_add(slots)?",
            "end: first.checked_add(1)?",
        ),
        (
            FIGURE,
            "anchor.checked_add(reserved)?",
            "anchor.checked_sub(reserved)?",
        ),
        (FIGURE, "inside: 2,", "inside: 1,"),
        (
            FIGURE,
            "inside <= 0_i32 || outside <= 0_i32",
            "inside < 0_i32 || outside < 0_i32",
        ),
        (
            FIGURE,
            "self.size.inline() > grid.line_extent",
            "self.size.inline() >= grid.line_extent",
        ),
        (FIGURE, "if depth <= remaining", "if depth < remaining"),
        (
            FIGURE,
            "depth.checked_sub(remaining)?",
            "remaining.checked_sub(depth)?",
        ),
        (
            FIGURE,
            "remaining.weighted(self.outside)? >= overflow.weighted(self.inside)?",
            "remaining.weighted(self.outside)? > overflow.weighted(self.inside)?",
        ),
        (
            FIGURE,
            "Some(IllustrationPosition::ColumnFoot)",
            "Some(IllustrationPosition::NextColumn)",
        ),
        (
            MODEL,
            "room * outside ≥ (depth - room) * inside",
            "room * outside > (depth - room) * inside",
        ),
        (
            MODEL,
            "if extent * weight ≤ 4611686018427387903",
            "if extent * weight ≤ 2147483647",
        ),
        (
            AXIS,
            ".checked_mul(i64::from(factor))",
            ".checked_add(i64::from(factor))",
        ),
        (NOTES, "note.anchor < at.body", "note.anchor <= at.body"),
        (
            NOTES,
            "at.notes = at.notes.checked_add(1)?",
            "at.notes = at.notes.checked_add(2)?",
        ),
        (
            NOTES,
            "if first && at.body != start.body",
            "if first && at.body == start.body",
        ),
        (
            NOTES,
            "self.depth.half_rounded_up()",
            "self.depth.quarter_rounded_up()",
        ),
        (
            NOTES,
            "remaining.checked_sub(block_extent(2))",
            "remaining.checked_sub(block_extent(1))",
        ),
        (NOTES, "if at == start", "if at != start"),
        (
            MODEL,
            "some rest => notePrefix false rest ds + 1",
            "some rest => notePrefix true rest ds + 1",
        ),
        (
            MODEL,
            "if free < depth then none",
            "if free ≤ depth then none",
        ),
        (
            MODEL,
            "noteCost first d + bandCost false ds",
            "noteCost first d + bandCost true ds",
        ),
        (AXIS, "cell > self", "cell >= self"),
        (
            AXIS,
            "self.units.checked_rem(cell.units)?",
            "self.units.checked_div(cell.units)?",
        ),
        (
            GRID,
            "self.line_extent.whole_cells(cell)",
            "cell.whole_cells(self.line_extent)",
        ),
        (
            MODEL,
            "available - available % cell, available % cell",
            "available, available % cell",
        ),
        (
            CURSOR,
            "start.mode == WritingMode::VerticalRl",
            "start.mode == WritingMode::HorizontalTb",
        ),
        (
            CURSOR,
            "total.div_ceil(columns)",
            "total.div_euclid(columns)",
        ),
        (
            CURSOR,
            "reserved.checked_add(1)?",
            "reserved.checked_add(0)?",
        ),
        (CURSOR, "row.checked_rem(rows)?", "row.checked_div(rows)?"),
        (
            MODEL,
            "max (alignPage total columns) (reserved + 1)\n",
            "min (alignPage total columns) (reserved + 1)\n",
        ),
        (
            CURSOR,
            "self.slot == self.grid.lines",
            "self.slot < self.grid.lines",
        ),
        (
            CURSOR,
            "self.ordinal.checked_add(1)?",
            "self.ordinal.checked_add(2)?",
        ),
        (CURSOR, "cursor.slot == 0_i32", "cursor.slot != 0_i32"),
        (
            CURSOR,
            "boundary == HeadingStart::Column",
            "boundary != HeadingStart::Column",
        ),
        (
            CURSOR,
            "aligned.ordinal.div_ceil(columns)",
            "aligned.ordinal.div_euclid(columns)",
        ),
        (
            CURSOR,
            "HeadingStart::Recto && page % 2 == 1",
            "HeadingStart::Recto && page % 2 == 0",
        ),
        (
            CURSOR,
            "HeadingStart::Verso && page % 2 == 0",
            "HeadingStart::Verso && page % 2 == 1",
        ),
        (
            MODEL,
            "(ordinal + columns - 1) / columns",
            "ordinal / columns",
        ),
        (
            MODEL,
            "oddPage && first % 2 == 1",
            "oddPage && first % 2 == 0",
        ),
    ];

    #[test]
    fn region_break_costs_stop_at_paragraph_and_requested_boundaries() {
        const FLOW: &str = "crates/jlreq-core/src/region.rs";
        grid_rejects(&[
            (
                FLOW,
                ".take_while(|line| line.paragraph == previous.paragraph)",
                ".filter(|line| line.paragraph == previous.paragraph)",
            ),
            (
                FLOW,
                ".take_while(|line| line.paragraph == after.paragraph)",
                ".filter(|line| line.paragraph == after.paragraph)",
            ),
            (
                FLOW,
                "head_lines < usize::from(orphan)",
                "head_lines <= usize::from(orphan)",
            ),
            (
                FLOW,
                "tail < usize::from(widow)",
                "tail <= usize::from(widow)",
            ),
            (FLOW, "after.starts_region ||", "after.starts_region &&"),
            (
                FLOW,
                ".rposition(FlowLine::starts_region)",
                ".position(FlowLine::starts_region)",
            ),
        ]);
    }

    #[test]
    fn table_fragments_report_the_requested_width_and_measured_depth() {
        let page = "crates/jlreq-conformance/src/footnotes.rs";
        grid_rejects(&[
            (page, "part.depth().units()", "0"),
            (page, "table.inline", "table.mark.byte"),
        ]);
    }

    #[test]
    fn page_grid_rejects_early_or_skipped_boundaries() {
        grid_rejects(BOUNDARY_REWRITES);
        let notes = "crates/jlreq/src/engine/layout/footnotes.rs";
        grid_rejects(&[
            (notes, ".get_mut(note.index)", ".get_mut(0)"),
            (
                notes,
                "Source::Margin(note.index, rule)",
                "Source::Margin(0, rule)",
            ),
        ]);
    }

    #[test]
    fn page_grids_keep_ruby_shaping_boundaries() {
        grid_rejects(&[
            (
                "crates/jlreq/src/engine/layout.rs",
                "offsets.extend(runs.iter().map(|run| run.base().end))",
                "offsets.push(base.end)",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "mandatory_breaks: &state.shaping_boundaries",
                "mandatory_breaks: &document.mandatory_breaks",
            ),
            (
                "crates/jlreq/src/engine/layout/labels.rs",
                "shaping_boundaries: super::base_shaping_boundaries(&document)",
                "shaping_boundaries: state.shaping_boundaries.clone()",
            ),
        ]);
    }

    #[test]
    fn page_grid_rejects_a_lost_paragraph_setting() {
        let paragraph = "crates/jlreq/src/engine/layout.rs";
        let label = "crates/jlreq/src/engine/layout/labels.rs";
        let area = "crates/jlreq/src/pages/parallel.rs";
        let horizontal = "WritingMode::HorizontalTb";
        grid_rejects(&[
            (paragraph, "(alignment)", "(options.alignment)"),
            (
                paragraph,
                ".writing_mode(options.writing_mode)",
                ".writing_mode(WritingMode::HorizontalTb)",
            ),
            (paragraph, "(widow)", "(options.widow)"),
            (label, "body.writing_mode", horizontal),
            (area, "self.core.writing_mode()", horizontal),
        ]);
    }

    #[test]
    fn page_grid_rejects_a_note_in_the_list_of_another_kind() {
        grid_rejects(&[
            (
                "crates/jlreq/src/result.rs",
                "&[crate::NoteFragment] {\n        &self.footnotes",
                "&[crate::NoteFragment] {\n        &self.sidenotes",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "crate::NoteFragment::record(\n                        if note.side {",
                "crate::NoteFragment::record(\n                        if !note.side {",
            ),
        ]);
    }

    #[test]
    fn page_grid_preserves_the_reason_for_each_failed_placement() {
        grid_rejects(&[
            (
                "crates/jlreq/src/engine/preparation.rs",
                "self.core_error(*cause, limits)",
                "LayoutError::invalid_document(cause.code(), None, cause.message())",
            ),
            (
                "crates/jlreq/src/engine/preparation.rs",
                "LayoutError::invalid_document(error.code(), None, error.message())",
                "LayoutError::invalid_document(error.code(), None, error.code())",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "state.call.page_error(&error, options.limits)",
                "state.call.page_error(&jlreq_core::PageError::NoPlacement, options.limits)",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "the page plan omits a measured line",
                "a page item was too large",
            ),
        ]);
    }

    fn grid_rejects(changes: &[(&str, &str, &str)]) {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let accepted = super::page_grid::check(&tree).map_err(|error| error.to_string());
        assert_eq!(accepted, Ok(()), "production starts");
        for &(path, before, after) in changes {
            let original = tree.text(path).expect("module").to_owned();
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), original.replace(before, after));
            assert!(
                super::page_grid::check(&tree).is_err(),
                "accepted {after} in {path}"
            );
            tree.texts.insert(path.to_owned(), original);
        }
    }

    const SEQUENCE_REWRITES: &[(&str, &str)] = &[
        ("edge.closed = tables.closed;", "edge.closed.clear();"),
        (
            "&mut edge.state.remaining, &edge.closed",
            "&mut edge.state.remaining, &[]",
        ),
        (
            "HeadingStart::Page | HeadingStart::Recto | HeadingStart::Verso",
            "HeadingStart::Page",
        ),
        (
            "edge.state.sides.take(), work.index",
            "edge.state.sides, work.index",
        ),
        ("if last != at {", "if last == at {"),
        (
            ".flat_map(|s| s.side_offsets.iter().copied())",
            ".flat_map(|s| s.side_offsets.iter().rev().copied())",
        ),
        ("sides: self.sides,", "sides: None,"),
        (
            "if block.plan.has_sidenotes() {",
            "if !block.plan.has_sidenotes() {",
        ),
        (
            "plan.finish_sidenotes(first, rows)",
            "plan.finish_sidenotes(first, &mut Vec::new())",
        ),
        (
            "if !work.plan.has_sidenotes() {",
            "if work.plan.has_sidenotes() {",
        ),
        ("plan.endnote(i).is_none()", "plan.endnote(i).is_some()"),
        (
            "plan.endnote_measure(note, cell, state.lines > 0)",
            "plan.endnote_measure(note, cell, false)",
        ),
        (
            "state.endnote.unwrap_or((current, BlockExtent::zero()))",
            "(current, BlockExtent::zero())",
        ),
        (
            "plan.endnote_space(note, (at, previous), (measure, inset, depth))",
            "plan.endnote_space(note, (at, previous), (inset, measure, depth))",
        ),
        (
            "edge.state.endnote = Some((at, total))",
            "edge.state.endnote = None",
        ),
        (
            "rows.push((step.at, step.inset, depth.reserved))",
            "rows.push((step.at, InlineExtent::zero(), depth.reserved))",
        ),
        (
            "endnote_positions(note, mode, &rows)",
            "endnote_positions(note, mode, &[])",
        ),
        (
            "*pos = at.with_interlinear(pos.interlinear_before());",
            "*pos = at;",
        ),
        (
            "InlineHeading::metrics(\n                placed.inline_origin(),\n                placed.inline_extent(),\n                depth.reserved,",
            "InlineHeading::metrics(\n                placed.inline_origin(),\n                placed.inline_extent(),\n                placed.block_extent(),",
        ),
        ("Ok(depth.reserved)", "Ok(depth.full.narrow())"),
        (
            "result.max_reserved.max(depth.reserved)",
            "result.max_reserved.min(depth.reserved)",
        ),
        (
            "position.with_interlinear(depth.before)",
            "position.with_interlinear(BlockExtent::zero())",
        ),
        (
            "cell.with_interlinear(row.interlinear_before())",
            "cell.with_interlinear(BlockExtent::zero())",
        ),
        (
            "cursor.advanced_by(depth.full)",
            "cursor.advanced_by(WideExtent::from_extent(depth.reserved))",
        ),
        ("on_grid: true,", "on_grid: false,"),
        (
            ".reserve_notes((occupied, edge.state.remaining), &edge.state.spans, range)",
            ".reserve_notes((occupied, edge.state.remaining), &SpanColumns::default(), range)",
        ),
        (
            "edge.state.at = notes.at;\n            edge.state.table_split = true;",
            "edge.state.at = notes.at;\n            edge.state.table_split = false;",
        ),
        (
            "(work.paragraph.writing_mode, &edge.state.spans),",
            "(work.paragraph.writing_mode, &SpanColumns::default()),",
        ),
        (
            "steps.partition_point(|step| step.paragraph_index < edge.step.paragraph_index)",
            "steps.len()",
        ),
        ("step.at = fold.line(index)?;", "step.at = fold.line(0)?;"),
        (
            "self.state.active.is_empty()\n            && self.step.tables.is_empty()",
            "!self.state.active.is_empty()\n            && self.step.tables.is_empty()",
        ),
        (
            ".record(\n                (plan, self.step.paragraph_index),\n                (self.step.at, after),\n                free,\n            )",
            ".record(\n                (plan, self.step.paragraph_index),\n                (self.step.at, after),\n                false,\n            )",
        ),
        (
            "edge.track_columns(work.plan, active.is_empty())?;",
            "edge.track_columns(work.plan, false)?;",
        ),
        (
            "let start = state.spans.start(start);\n            self.charge_line(work, line)?;\n            let Some((_, initial))",
            "let start = start;\n            self.charge_line(work, line)?;\n            let Some((_, initial))",
        ),
        (
            "strip.measure = measure;",
            "strip.measure = work.paragraph.text.size().inline();",
        ),
        ("edge.fold = Some(fold);", "edge.fold = None;"),
        (
            ".reserve(plan, fold, edge.state.at)",
            ".reserve(plan, fold, state.at)",
        ),
        ("edge.step.at = start;", "edge.step.at = state.at;"),
        (
            "heading.heading().with_start(HeadingStart::Auto)",
            "heading.heading().with_start(HeadingStart::Recto)",
        ),
        (
            "if state.inline_rows.is_empty() &&",
            "if !state.inline_rows.is_empty() &&",
        ),
        (
            "edge.state.inline_rows = rows;",
            "edge.state.inline_rows.clear();",
        ),
        ("strip.at != start", "strip.at == start"),
        ("strip.active.iter().any(|band| band.is_heading())", "false"),
        (
            "line.context.start..line.context.end",
            "line.context.start..line.context.start",
        ),
        (
            "edge.step.heading = Some(centers);",
            "edge.step.heading = None;",
        ),
        (
            "\n                edge.state.keep = true;",
            "\n                edge.state.keep = false;",
        ),
        (
            "\n            edge.state.keep = true;",
            "\n            edge.state.keep = false;",
        ),
        (
            "!state.keep || state.active.is_empty()",
            "!state.keep && state.active.is_empty()",
        ),
        (
            "plan.inline_heading(i).is_none()",
            "plan.inline_heading(i).is_some()",
        ),
        (
            "state.booked.is_some() || heading.start() == HeadingStart::Auto",
            "heading.start() == HeadingStart::Auto",
        ),
        ("(at.page(), at.column())", "(at.column(), at.page())"),
        (
            "self.picture_columns().cmp(other.picture_columns())",
            "other.picture_columns().cmp(self.picture_columns())",
        ),
        (
            ".flat_map(|step| {\n            step.pictures",
            ".flat_map(|step| {\n            step.tables",
        ),
        ("self.state.booked.take()", "None"),
        (
            "plan.relative_choice(picture, room)",
            "plan.relative_choice(picture, bottom)",
        ),
        (
            "plan.relative_space(bottom, row.slot) >= picture.size().block()",
            "plan.relative_space(bottom, row.slot) > picture.size().block()",
        ),
        (
            "self.shift = Some((row.slot, floor));",
            "self.shift = None;",
        ),
        (
            "self.state.spans.suffix(plan, used, row.slot)?",
            "self.state.spans.suffix(plan, used, 0)?",
        ),
        (
            "s.at.ordinal == source && s.at.used >= first",
            "s.at.ordinal == source && s.at.used > first",
        ),
        (
            "step.at.shifted(first, floor)?",
            "step.at.shifted(first, 0)?",
        ),
        (
            "self.state.booked = Some(after)",
            "self.state.booked = None",
        ),
        (
            "edge.state.booked.is_some() && work.plan.has_table(&range)",
            "edge.state.booked.is_none() && work.plan.has_table(&range)",
        ),
        ("page.relative.push(Registered { index, item });", ""),
        ("step.move_objects_to(&mut result);", ""),
        ("result.illustrations.push(Registered { index, item });", ""),
        (
            "failed_table: Option<(usize, usize, usize)>,",
            "failed_table: Option<(usize, usize, u32)>,",
        ),
        (
            "(origin == start).then_some(id)",
            "(origin <= start).then_some(id)",
        ),
        ("work.failed_table.max(", "work.failed_table.min("),
        ("line.source_start, byte, id", "byte, line.source_start, id"),
        (
            "let offset = item.candidates.get(start)?.offset;",
            "let offset = 0;",
        ),
        (
            "block.failed_table = None;",
            "block.failed_table = Some((0,0,0));",
        ),
        (
            "if self.unplaced_table.is_some()",
            "if self.unplaced_table.is_none()",
        ),
        (
            "self.unplaced_table = Some(id);",
            "self.unplaced_table = None;",
        ),
        ("self.unplaced_table\n    }", "None\n    }"),
        (
            "let targets = graph.entry((index, end)).or_default();",
            "let targets = graph.entry((index, start)).or_default();",
        ),
        (
            "type Graph = BTreeMap<(usize, usize), Layer>;",
            "type Graph = BTreeMap<(usize, usize), Vec<Layer>>;",
        ),
        ("graph.last_key_value()", "graph.first_key_value()"),
        ("|(&(index, _), _)| index", "|(&(_, index), _)| index"),
        ("self.unplaced = last.map", "self.transitions = last.map"),
        ("self.unplaced\n    }", "None\n    }"),
        (
            "tables.after.ordinal != edge.step.at.ordinal",
            "tables.after.ordinal == edge.step.at.ordinal",
        ),
        (
            "page.tables.push(Registered { index, item });",
            "drop(item);",
        ),
        ("edge.state.at = tables.after;", "edge.state.at = occupied;"),
        (
            "edge.state.remaining = tables.remaining;",
            "edge.state.remaining = None;",
        ),
        ("self.table_split ||", "!self.table_split ||"),
        (
            "self.at.used == 0_i32 && self.remaining.is_some()",
            "self.at.used > 0_i32 && self.remaining.is_some()",
        ),
        ("moved || self.carried()", "moved && self.carried()"),
        ("space = plan.orphan_cost(self.lines);", "space = 0;"),
        (
            "self.lines.checked_add(usize::from(plan.widow()))?",
            "usize::from(plan.widow())",
        ),
        (
            ".reserve_notes((occupied, edge.state.remaining), &edge.state.spans, range)",
            ".reserve_notes((occupied, None), &edge.state.spans, range)",
        ),
        ("edge.state.at = notes.at;", "edge.state.at = occupied;"),
        (
            "edge.step.notes = notes.placed;",
            "edge.step.notes = Vec::new();",
        ),
        (
            "edge.state.remaining = notes.remaining;",
            "edge.state.remaining = None;",
        ),
        (
            "self.remaining.filter(|_| slot.ordinal == self.at.ordinal)",
            "self.remaining",
        ),
        (
            "step.notes.iter().copied()",
            "step.notes.iter().rev().copied()",
        ),
        ("state.heading.is_empty()", "true"),
        (
            "let keep = line.is_last && work.plan.has_room(strip.after);",
            "let keep = false;",
        ),
        (
            "\n            edge.state.heading = depths;",
            "\n            edge.state.heading = Vec::new();",
        ),
        (
            "\n                edge.state.heading = depths;",
            "\n                edge.state.heading = Vec::new();",
        ),
        ("strip.after = strip.at;", "strip.at = strip.after;"),
        (
            "\n            edge.step.heading = Some(positions);",
            "\n            edge.step.heading = None;",
        ),
        (
            "\n                edge.step.heading = Some(positions);",
            "\n                edge.step.heading = None;",
        ),
        (
            "\n        let mut depths = state.heading.clone();",
            "\n        let mut depths = Vec::new();",
        ),
        (
            "\n            let mut depths = state.heading.clone();",
            "\n            let mut depths = Vec::new();",
        ),
        (
            "&& state.remaining.is_none()) || state.keep",
            "&& state.remaining.is_none())",
        ),
        ("result.positions = group;", "result.positions.clear();"),
        (
            "if capped.overrun { 0 } else { path.cost.overrun }",
            "if capped.overrun { path.cost.overrun } else { 0 }",
        ),
        (
            "if capped.rest { 0 } else { path.cost.rest }",
            "path.cost.rest",
        ),
        (
            "let dest = state.next_paragraph();",
            "let dest = State::default();",
        ),
        (
            ".ends_paragraph(start, last, block.paragraph.text.clusters().is_empty())",
            ".ends_paragraph(start, last, false)",
        ),
        ("after.paragraph_index == before.paragraph_index", "true"),
        (
            "let next = (index.checked_add(1).ok_or_else(invalid)?, 0);",
            "let next = (index, 0);",
        ),
        (
            "lines: 0,\n            endnote: None,\n            pending: Vec::new(),",
            "lines: self.lines,\n            endnote: None,\n            pending: Vec::new(),",
        ),
        (
            "queue.extend([(cost, space, next, dest)])",
            "queue.extend([(cost, 0, next, dest)])",
        ),
        (
            "let range = (work.index, line.source_start)..(work.index, line.candidate.offset);\n            let Some(strip)",
            "let range = (0, line.source_start)..(work.index, line.candidate.offset);\n            let Some(strip)",
        ),
        (
            "let line = edge.step.line;\n        let range = (work.index, line.source_start)",
            "let line = edge.step.line;\n        let range = (0, line.source_start)",
        ),
        (
            "step.paragraph_index == index",
            "step.paragraph_index != index",
        ),
        ("if self.lines > 0", "if self.lines == 0"),
        (
            "key(self)\n            .cmp(&key(other))",
            "key(other)\n            .cmp(&key(self))",
        ),
        ("for overrun in [false, true]", "for overrun in [false]"),
        ("for rest in [false, true]", "for rest in [true]"),
        ("left.compare(right, capped)", "right.compare(left, capped)"),
        (
            "winners.contains(&id).then_some(path)",
            "(!winners.contains(&id)).then_some(path)",
        ),
        ("cost_sum(self.cost, edge.cost)", "edge.cost"),
        ("self.space.checked_add(edge.space)?", "edge.space"),
        (
            "pending.retain(|n| *n > lines)",
            "pending.retain(|n| *n >= lines)",
        ),
        (
            "step.at.ordinal != self.at.ordinal",
            "step.at.ordinal == self.at.ordinal",
        ),
        ("[Some(at), next, beyond]", "[Some(at), None, beyond]"),
        ("[Some(at), next, beyond]", "[Some(at), next, None]"),
        ("plan.break_cost(booked, 0, None)?", "0"),
        (
            "let measure = strip.measure;\n        work.paragraph.line_extent = measure;",
            "let measure = strip.measure;\n        work.paragraph.line_extent = initial;",
        ),
        (
            "if line.candidate.mandatory",
            "if !line.candidate.mandatory",
        ),
        (
            "l.compare(r, Ceilings::default())",
            "r.compare(l, Ceilings::default())",
        ),
        (
            "if bought.steps.len() == path.steps.len()",
            "if bought.steps.len() != path.steps.len()",
        ),
        (
            "let depth = self.page_depth(work, line)?;\n            let active =",
            "let depth = block_extent(1);\n            let active =",
        ),
        (
            "let depth = self.page_depth(work, line)?;\n        let current =",
            "let depth = block_extent(1);\n        let current =",
        ),
        (
            "work.paragraph.line_extent = step.measure;",
            "work.paragraph.line_extent = work.plan.grid.line_extent();",
        ),
    ];

    #[test]
    fn page_search_requires_the_same_cost_order_and_available_measures() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        let file = "crates/jlreq-core/src/pipeline/composition/pagination.rs";
        assert!(errors.is_empty(), "{errors:?}");
        let accepted = super::search::check(&tree, &list).map_err(|error| error.to_string());
        assert_eq!(accepted, Ok(()), "production search");
        let original = tree.text(file).expect("paginated search").to_owned();
        for &(before, after) in SEQUENCE_REWRITES {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(
                super::search::check(&tree, &list).is_err(),
                "accepted {after}"
            );
        }
        tree.texts.insert(file.to_owned(), original);
        let composer = "crates/jlreq-core/src/pipeline/composition.rs";
        let stale = tree
            .text(composer)
            .expect("composer")
            .replace("self.unplaced = None;", "self.unplaced = Some(0);");
        tree.texts.insert(composer.to_owned(), stale);
        assert!(super::search::check(&tree, &list).is_err());
    }

    #[test]
    fn transport_reports_the_first_excess_byte_at_every_read_boundary() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let file = "crates/jlreq-conformance/src/transport.rs";
        let original = tree.text(file).expect("transport").to_owned();
        super::wire::check(&tree, &list).expect("production transport");
        for (before, after) in [
            ("message < stream", "message <= stream"),
            ("counts.content > left", "counts.content >= left"),
            ("counts.consumed > left", "counts.consumed >= left"),
            ("!over_stream ||", "over_stream ||"),
            (".checked_sub(counts.line)", ".checked_sub(counts.total)"),
            (
                ".checked_add(counts.consumed)",
                ".checked_add(counts.content)",
            ),
            ("content: bytes.len()", "content: chunk.len()"),
            ("reader.consume(consumed)", "reader.consume(1)"),
            ("!line.is_empty()", "line.is_empty()"),
            ("bytes = terminated.unwrap_or(chunk)", "bytes = chunk"),
        ] {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(
                super::wire::check(&tree, &list).is_err(),
                "accepted {after}"
            );
        }
    }

    #[test]
    fn the_entry_point_checks_utf8_then_counts_messages_before_parsing() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let file = "crates/jlreq-conformance/src/sample_engine.rs";
        let original = tree.text(file).expect("engine").to_owned();
        let (entry, _) = original.split_once("\n#[cfg(test)]").expect("engine tests");
        super::wire::check(&tree, &list).expect("production entry point");
        for (before, after) in [
            (
                "const MAX_MESSAGES: usize = 200_000;",
                "const MAX_MESSAGES: usize = 200_001;",
            ),
            (
                "const MAX_STREAM_BYTES: usize = 256",
                "const MAX_STREAM_BYTES: usize = 255",
            ),
            (
                "run_stream(&mut input, &mut output, MAX_MESSAGES)",
                "run_stream(&mut input, &mut output, 1)",
            ),
            ("ExitCode::from(2)", "ExitCode::from(0)"),
            ("&& read_limited_line(", "|| read_limited_line("),
            (
                "transport::has_line_feed(&line, previous_total, total_bytes)",
                "true",
            ),
            ("Ok(None) => continue", "Ok(None) => break"),
            ("*count <= max_messages", "*count < max_messages"),
            ("decode_line(&line)", "decode_line(&[])"),
            ("parse_json(line).map_err(", "parse_json(\"\").map_err("),
            (
                "validate_envelope(&envelope, false).map_err",
                "validate_envelope(&envelope, true).map_err",
            ),
            (".write_all(b\"\\n\")", ".write_all(b\"\\r\")"),
            (
                "total_bytes == previous_total",
                "total_bytes != previous_total",
            ),
        ] {
            assert_eq!(entry.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), original.replacen(before, after, 1));
            assert!(
                super::wire::check(&tree, &list).is_err(),
                "accepted {after}"
            );
        }
    }

    #[test]
    fn json_whitespace_progress_requires_a_consumed_character() {
        let root = workspace_root().expect("workspace");
        let source =
            std::fs::read_to_string(root.join("crates/jlreq-conformance/src/strict_json.rs"))
                .expect("reader");
        let step = "while let Some(_space) =";
        assert_eq!(source.matches(step).count(), 1);
        assert_eq!(
            super::wire::json_report(&source).expect("each iteration consumes a character"),
            "json\t127\t1\t2\n"
        );
        for pattern in ["None", "_", "Some(' ')"] {
            let altered = source.replace(step, &format!("while let {pattern} ="));
            assert!(super::wire::json_report(&altered).is_err(), "{pattern}");
        }
    }

    #[test]
    fn repeated_keys_include_every_object_and_need_the_end_of_the_text() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let file = "crates/jlreq-conformance/src/strict_json.rs";
        let original = tree.text(file).expect("JSON reader").to_owned();
        super::wire::check(&tree, &list).expect("production reader");
        for (before, after) in [
            ("self.repeated = true", "self.repeated = false"),
            ("if reader.repeated", "if !reader.repeated"),
            ("repeated: false", "repeated: true"),
            (
                "values.push(self.read_value(depth)?)",
                "values.push(Value::Null)",
            ),
            (
                "let value = self.read_value(depth)?",
                "let value = Value::Null",
            ),
            (
                "reader.input.next().is_some()",
                "reader.input.next().is_none()",
            ),
            ("JsonFault::Keys);", "JsonFault::Integer);"),
            ("JsonFault::Integer);", "JsonFault::Keys);"),
            ("expected one complete JSON value", "only part of a value"),
            ("object key appears more than once", "invalid JSON"),
            ("self.expect(':')?", "self.expect(',')?"),
            ("object.entry(name)", "object.entry(String::new())"),
            (
                "self.array(depth.checked_sub(1)",
                "self.array(depth.checked_sub(0)",
            ),
            (
                "self.visit_map(depth.checked_sub(1)",
                "self.visit_map(depth.checked_sub(0)",
            ),
            (
                "self.literal(&['u', 'l', 'l']).map(|()| Value::Null)",
                "self.literal(&['u', 'l']).map(|()| Value::Null)",
            ),
            (
                "self.literal(&['r', 'u', 'e']).map(|()| Value::Bool(true))",
                "self.literal(&['r', 'u', 'e']).map(|()| Value::Bool(false))",
            ),
            (
                "literal(&['a', 'l', 's', 'e'])",
                "literal(&['a', 'l', 's'])",
            ),
            (
                "' ' | '\\n' | '\\t' | '\\r'",
                "' ' | '\\n' | '\\t' | '\\u{3000}'",
            ),
        ] {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(
                super::wire::check(&tree, &list).is_err(),
                "accepted {after}"
            );
        }
    }

    #[test]
    fn number_checks_separate_spelling_from_integer_bounds() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let mut list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let file = "crates/jlreq-conformance/src/strict_json.rs";
        let original = tree.text(file).expect("JSON reader").to_owned();
        super::wire::check(&tree, &list).expect("production reader");
        let position = list
            .iter()
            .position(|row| row.name == "Jlreq.Wire.token_range")
            .expect("the integer range theorem");
        let removed = list.remove(position);
        assert!(
            super::wire::check(&tree, &list).is_err(),
            "missing integer binding"
        );
        list.insert(position, removed);
        for (before, after) in [
            ("if reader.outside {", "if !reader.outside {"),
            ("Ok(Value::from(number))", "Ok(Value::from(number.max(1)))"),
            ("token.parse::<i64>()", "token.parse::<i32>()"),
            (
                "if !number_syntax(token.as_bytes())",
                "if number_syntax(token.as_bytes())",
            ),
            ("[b'.', decimal @ ..]", "[b',', decimal @ ..]"),
            (
                "matches!(after_digits(magnitude), Some([]))",
                "after_digits(magnitude).is_some()",
            ),
            ("rest.len() < input.len()", "rest.len() <= input.len()"),
            (
                "'\"' => self.string().map(Value::String)",
                "'\"' => self.read_number('0')",
            ),
            ("self.outside = true", "self.outside = false"),
            ("token.push(ch)", "token.push('1')"),
        ] {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(
                super::wire::check(&tree, &list).is_err(),
                "accepted {after}"
            );
        }
    }

    #[test]
    fn two_scalar_rows_reject_padding_and_reversed_lookups() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let rejects = |source: &Tree| {
            super::Projection::Appendix
                .finding(source, &catalogue)
                .is_some()
        };
        assert!(!rejects(&tree));
        let path = "crates/jlreq-core/src/spec.rs";
        for (file, before, after) in [
            (path, "if listing.key_len == 2", "if listing.key_len == 1"),
            (path, "*slot = listing.key;", "*slot = [1, 0];"),
            (
                path,
                "listings.is_empty() && slots.is_empty()",
                "listings.is_empty() || slots.is_empty()",
            ),
            (
                path,
                ".binary_search(&[u32::from(first), u32::from(second)])",
                ".binary_search(&[u32::from(second), u32::from(first)])",
            ),
            (
                path,
                ".binary_search(&[u32::from(first), u32::from(second)])",
                ".binary_search(&[u32::from(first), 0])",
            ),
            (
                "proofs/lean/Jlreq/Appendix.lean",
                "if row.1 = 2 then some row.2",
                "if row.1 = 1 then some row.2",
            ),
        ] {
            let original = tree.text(file).expect("module").to_owned();
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(rejects(&tree), "accepted {after}");
            tree.texts.insert(file.to_owned(), original);
        }
    }

    fn line_rejects(changes: &[(&str, &[(&str, &str)])]) {
        let root = workspace_root().expect("workspace");
        let files = [
            "crates/jlreq-core/src/pipeline/placement.rs",
            "proofs/lean/Jlreq/Occurrence.lean",
            "proofs/lean/Jlreq/LineComposition.lean",
            "proofs/lean/Jlreq/Appendix.lean",
            "crates/jlreq-core/src/pipeline/adjustment.rs",
            "crates/jlreq-core/src/pipeline/ruby.rs",
        ];
        let mut input = tree(
            files
                .into_iter()
                .map(|path| {
                    let source = std::fs::read_to_string(root.join(path)).expect("line source");
                    (path, source)
                })
                .collect(),
        );
        let rejects = |source: &Tree| super::Projection::Occurrence.finding(source, &[]).is_some();
        assert!(!rejects(&input));
        for &(file, edits) in changes {
            let original = input.text(file).expect("source").to_owned();
            for &(before, after) in edits {
                assert_eq!(original.matches(before).count(), 1, "{before}");
                input
                    .texts
                    .insert(file.to_owned(), original.replace(before, after));
                assert!(rejects(&input), "accepted {after}");
            }
            input.texts.insert(file.to_owned(), original);
        }
    }

    #[test]
    fn a_sentence_space_depends_on_the_mark_role_and_local_measure() {
        line_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/ruby.rs",
                &[
                    (
                        "if class_of_cluster_with_style(paragraph, style, ordinal) != crate::spec::IDEOGRAPHIC_SPACE",
                        "if class_of_cluster_with_style(paragraph, style, ordinal) == crate::spec::IDEOGRAPHIC_SPACE",
                    ),
                    (
                        "mark.role() != Some(ClusterRole::SentenceTerminator)",
                        "mark.role() == Some(ClusterRole::SentenceTerminator)",
                    ),
                    (
                        "Some(total) if total <= WideExtent::from_extent(measure)",
                        "Some(total) if total < WideExtent::from_extent(measure)",
                    ),
                    (
                        "is_western_word_space(paragraph, ordinal) || is_sentence_final_one_em(paragraph, style, ordinal)",
                        "is_western_word_space(paragraph, ordinal) && is_sentence_final_one_em(paragraph, style, ordinal)",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/LineComposition.lean",
                &[(
                    "(if occupied + em ≤ measure then em else 0, 0)",
                    "(if occupied + em < measure then em else 0, 0)",
                )],
            ),
        ]);
    }

    #[test]
    fn a_permitted_grouped_sign_changes_all_three_spacing_decisions() {
        line_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/ruby.rs",
                &[
                    ("Some('%' | '％')", "Some('％')"),
                    (
                        "KinsokuLevel::Loose | KinsokuLevel::VeryLoose",
                        "KinsokuLevel::Loose",
                    ),
                    (
                        "let after = percent_class(style, before, after, following_character);",
                        "let after = after;",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/pipeline/adjustment.rs",
                &[
                    (
                        "let after = percent_class(style, before, after, after_character);",
                        "let after = 13;",
                    ),
                    (
                        "percent_class(style, before_class, after_class, after_character)",
                        "after_class",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Occurrence.lean",
                &[
                    (
                        "key = 0x25 ∨ key = 0xFF05) then 19",
                        "key = 0x25 ∨ key = 0xFF05) then 13",
                    ),
                    (
                        "if order = .book then .blank else upper",
                        "if order = .jis then .blank else upper",
                    ),
                    ("interiorSpace order 24 after", "interiorSpace order 24 13"),
                    ("reduction order 24 after", "reduction order 24 13"),
                ],
            ),
        ]);
    }

    #[test]
    fn expansion_depends_on_permission_kind_role_and_table_stage() {
        line_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/adjustment.rs",
                &[
                    (
                        "if before_class == 27 && after_class == 13 {",
                        "if before_class == 27 || after_class == 13 {",
                    ),
                    (
                        "before_character.is_some_and(|character| character.is_ascii_digit())",
                        "before_character.is_none_or(|character| character.is_ascii_digit())",
                    ),
                    ("if character == Some('々')", "if character != Some('々')"),
                    (
                        "(_, crate::spec::PROLONGED_SOUND_MARK) => 16",
                        "(_, crate::spec::PROLONGED_SOUND_MARK) => 10",
                    ),
                    (
                        "if character.is_some_and(crate::spec::is_hiragana)",
                        "if character.is_none_or(crate::spec::is_hiragana)",
                    ),
                    (
                        "&& cl_08_same_kind(style, before_character, after_character)",
                        "&& !cl_08_same_kind(style, before_character, after_character)",
                    ),
                    (
                        "&& style.expansion_order() == ExpansionOrder::Implementation",
                        "&& style.expansion_order() != ExpansionOrder::Implementation",
                    ),
                    (
                        "bounded: Some((cap, cell.stage))",
                        "bounded: Some((cap, 4))",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Appendix.lean",
                &[(
                    "let third := Adjustment.move 0 2 3 false",
                    "let third := Adjustment.move 0 4 3 false",
                )],
            ),
            (
                "proofs/lean/Jlreq/Occurrence.lean",
                &[
                    (
                        "key = 0x3005 ∧ (level = .veryLoose ∨ policy ≠ .prohibited) then 19",
                        "key = 0x3005 ∧ (level = .veryLoose ∧ policy ≠ .prohibited) then 19",
                    ),
                    ("if c = 10 then 16", "if c = 10 then 10"),
                    (
                        "if c = 11 then (if hiragana then 15 else 16)",
                        "if c = 11 then (if hiragana then 16 else 15)",
                    ),
                    ("0x30 ≤ x ∧ x < 0x3A", "0x30 ≤ x ∧ x < 0x39"),
                    (
                        "b = 27 ∧ western then .residual",
                        "b = 27 ∧ western then .blank",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn slot_weights_require_the_production_character_classifier() {
        line_rejects(&[(
            "crates/jlreq-core/src/pipeline/ruby.rs",
            &[(
                "ruby_spacing_slots_by(text, range, context, crate::spec::class_of)",
                "ruby_spacing_slots_by(text, range, context, |_, _| crate::spec::IDEOGRAPH)",
            )],
        )]);
    }

    #[test]
    fn line_breaks_reject_different_occurrences_and_table_exceptions() {
        line_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                &[
                    (
                        "if common_prohibition(raw_before, raw_after)",
                        "if !common_prohibition(raw_before, raw_after)",
                    ),
                    (
                        "if c_3_relaxes_boundary(style, pair, characters)",
                        "if !c_3_relaxes_boundary(style, pair, characters)",
                    ),
                    ("if cell.prohibited {", "if !cell.prohibited {"),
                    (
                        "!inseparable_member_pair(before_character, after_character)",
                        "inseparable_member_pair(before_character, after_character)",
                    ),
                    (
                        "(Some('〳' | '〴'), Some('〵'))",
                        "(Some('〳'), Some('〵'))",
                    ),
                    (
                        "style.grouped_numeral_before_western() == GroupedNumeralBeforeWestern::Breakable",
                        "style.grouped_numeral_before_western() != GroupedNumeralBeforeWestern::Breakable",
                    ),
                    (
                        "before_role != Some(ClusterRole::QuantitySymbol)",
                        "before_role == Some(ClusterRole::QuantitySymbol)",
                    ),
                    (
                        "!before_character.is_some_and(|character| character.is_ascii_digit())",
                        "!before_character.is_some_and(|character| character.is_ascii_alphabetic())",
                    ),
                    (
                        "style.inseparable_kind() == InseparableKind::MarkFamily",
                        "style.inseparable_kind() != InseparableKind::MarkFamily",
                    ),
                    (
                        "&& style.kinsoku_level() != KinsokuLevel::VeryStrict\n    {\n        if class == 10",
                        "&& style.kinsoku_level() == KinsokuLevel::VeryStrict\n    {\n        if class == 10",
                    ),
                    (
                        "either_member(crate::spec::POSTFIXED_ABBREVIATION, &['%', '％'])",
                        "either_member(crate::spec::POSTFIXED_ABBREVIATION, &['%'])",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/LineComposition.lean",
                &[
                    ("(0x3034, 0x3035)", "(0x3034, 0x3034)"),
                    ("x < 0x3A", "x ≤ 0x3A"),
                    ("24, 27 => grouped", "24, 27 => !grouped"),
                    ("27, 13 => !quantity", "27, 13 => quantity"),
                    (
                        "if cell = .joined then false",
                        "if cell = .joined then true",
                    ),
                    (
                        "else if exception level matrix false",
                        "else if !exception level matrix false",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn tab_signs_reject_inclusive_ends_and_forgotten_outer_lanes() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let rejects = |source: &Tree| {
            super::Projection::LineComposition
                .finding(source, &catalogue)
                .is_some()
        };
        assert!(!rejects(&tree));
        let path = "crates/jlreq-core/src/paragraph.rs";
        for (file, before, after) in [
            (
                path,
                "if !stacks_text_off_the_line(construct, writing_mode)",
                "if stacks_text_off_the_line(construct, writing_mode)",
            ),
            (
                path,
                "writing_mode == WritingMode::VerticalRl",
                "writing_mode == WritingMode::HorizontalTb",
            ),
            (
                path,
                "*last = (*last).max(end);",
                "*last = (*last).min(end);",
            ),
            (path, "ordinal >= reached", "ordinal > reached"),
            (
                path,
                "reached = reached.max(end);\n        ordinal",
                "reached = end;\n        ordinal",
            ),
            (
                path,
                ".zip(outside_lanes(&ends))",
                ".zip(outside_lanes(&[]))",
            ),
            (
                path,
                "            available = stops.iter();",
                "            available = [].iter();",
            ),
            (
                path,
                "available.next().is_none()",
                "available.next().is_some()",
            ),
            (
                "proofs/lean/Jlreq/LineComposition.lean",
                "ends.foldl max initial",
                "ends.foldl min initial",
            ),
        ] {
            let original = tree.text(file).expect("module").to_owned();
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(rejects(&tree), "accepted {after}");
            tree.texts.insert(file.to_owned(), original);
        }
    }

    #[test]
    fn display_charges_require_the_rates_and_single_cluster_rule_in_the_cost_decision() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(super::spec_findings(&tree, &list), Vec::<String>::new());
        let file = "docs/decisions/line-break-cost.md";
        let original = tree.text(file).expect("line cost decision").to_owned();
        for (before, after) in [
            (
                "strictly inside a formula construct",
                "at an endpoint of a formula construct",
            ),
            (
                "spans the whole of the paragraph's source",
                "spans part of the paragraph's source",
            ),
            ("0 if it is a math symbol", "1 if it is a math symbol"),
            (
                "5,184,000,000 if it is a math operator",
                "0 if it is a math operator",
            ),
            ("10,368,000,000 otherwise", "0 otherwise"),
            ("the cluster that begins at", "the cluster that ends at"),
            (
                "its source text is exactly one scalar value",
                "its source text starts with one scalar value",
            ),
            (
                "two or more scalar values is neither",
                "two or more scalar values uses the first class",
            ),
        ] {
            assert!(original.contains(before));
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(
                super::spec_findings(&tree, &list)
                    .iter()
                    .any(|msg| msg.contains(file)),
                "accepted {after}"
            );
        }
    }

    #[test]
    fn tab_supply_requires_the_declared_span_and_surplus_policy() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(super::spec_findings(&tree, &list), Vec::<String>::new());
        let file = "docs/decisions/tab-line-correspondence.md";
        let original = tree.text(file).expect("tab decision").to_owned();
        for (before, after) in [
            (
                "between mandatory breaks, and a surplus is allowed",
                "between arbitrary breaks, and a surplus is allowed",
            ),
            ("a surplus is allowed", "a surplus is prohibited"),
            ("a floor and not as an equality", "an equality"),
        ] {
            assert!(original.contains(before));
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(
                super::spec_findings(&tree, &list)
                    .iter()
                    .any(|msg| msg.contains(file)),
                "accepted {after}"
            );
        }
    }

    #[test]
    fn ruby_bisection_stops_at_a_single_total() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        let file = "crates/jlreq-core/src/pipeline/ruby.rs";
        assert!(errors.is_empty(), "{errors:?}");
        super::search::check(&tree, &list).expect("production search");
        let original = tree.text(file).expect("ruby").to_owned();
        for (before, after) in [
            ("for _ in 1..i64::BITS {", "loop {"),
            ("if lower >= upper {", "if lower > upper {"),
            ("upper = middle;", "upper = maximum_expansion;"),
            ("lower = middle.checked_add(1)?;", "lower = middle;"),
            ("build(upper)?", "build(lower)?"),
        ] {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(
                super::search::check(&tree, &list).is_err(),
                "accepted {after}"
            );
        }
        requires_theorem(super::Projection::Search, "Jlreq.Bisect.probes_length");
    }

    #[test]
    fn backtracking_requires_a_reachable_strictly_earlier_node() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        let file = "crates/jlreq-core/src/pipeline/composition.rs";
        assert!(errors.is_empty(), "{errors:?}");
        super::search::check(&tree, &list).expect("production search");
        let original = tree.text(file).expect("composer").to_owned();
        for (before, after) in [
            ("for _ in &self.nodes {", "loop {"),
            ("node.previous >= cursor", "node.previous > cursor"),
            ("node.cost == UNREACHED", "node.cost != UNREACHED"),
            (
                "self.nodes.len().checked_sub(1)",
                "self.nodes.len().checked_sub(2)",
            ),
            ("self.nodes.get(cursor)", "self.nodes.get(0)"),
            ("self.chosen.push(cursor)", "self.chosen.push(0)"),
            ("if cursor == 0", "if cursor == 1"),
            ("self.chosen.reverse();", ""),
            ("cursor = node.previous;", "cursor = 0;"),
            ("self.chosen.clear();\n        Err(", "Err("),
        ] {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), original.replace(before, after));
            assert!(
                super::search::check(&tree, &list).is_err(),
                "accepted {after}"
            );
        }
    }

    #[test]
    fn occurrence_keys_reject_lost_nuls_and_wrong_fallbacks() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let path = "crates/jlreq-core/src/spec.rs";
        let original = tree.text(path).expect("classification").to_owned();
        super::clauses::pair_lookup(&tree).expect("unmodified lookup");
        for (before, after) in [
            (
                "if second == Some('\\0') {\n        return None;",
                "if second != Some('\\0') {\n        return None;",
            ),
            (
                "second.map_or(0, u32::from)])",
                "second.map_or(1, u32::from)])",
            ),
            (
                "let Some(key) = occurrence_key(first, second)",
                "let Some(key) = occurrence_key(first, None)",
            ),
            (
                "if unlisted == UnlistedCodePoint::Ideographic || frame != Frame::Proportional {\n        IDEOGRAPH",
                "if unlisted == UnlistedCodePoint::Ideographic && frame != Frame::Proportional {\n        IDEOGRAPH",
            ),
            (
                "if candidates.is_empty() {\n        return unlisted_class(frame, unlisted);",
                "if candidates.is_empty() {\n        return IDEOGRAPH;",
            ),
        ] {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), original.replace(before, after));
            super::clauses::pair_lookup(&tree).expect_err("altered lookup");
        }
    }

    const HEADER_CHANGES: &[(&str, &[(&str, &str)])] = &[
        (
            "crates/jlreq-core/src/lib.rs",
            &[(
                "jlreq-2020-08-11+unicode-17.0.0",
                "jlreq-2020-08-11+unicode-17.0.1",
            )],
        ),
        (
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "else if !version then some 1",
                    "else if !version then some 2",
                ),
                (
                    "else if expected != rules then some 7",
                    "else if expected == rules then some 7",
                ),
            ],
        ),
        (
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "positive_i32(stop.get(\"position\"), \"tab position\")",
                    "non_negative_i32(stop.get(\"position\"), \"tab position\")",
                ),
                (
                    "offset == 0 || offset >= source.len()",
                    "offset == 0 || offset > source.len()",
                ),
                (
                    "offset == 0 || offset >= source.len()",
                    "offset >= source.len()",
                ),
                ("!source.is_char_boundary(offset) {", "false {"),
                (
                    "for entry in array(items, name)?",
                    "for entry in array(items, name)?.iter().skip(1)",
                ),
                (
                    "one_char(Some(character), \"tab character\")",
                    "string(Some(character), \"tab character\")",
                ),
                (
                    "if end > source.len() || !source.is_char_boundary(start) || !source.is_char_boundary(end) {",
                    "if end > source.len() || !source.is_char_boundary(end) {",
                ),
                (
                    "positive_u16(construct.get(\"cells\"),",
                    "i32_value(construct.get(\"cells\"),",
                ),
                (
                    "enum_string(Some(setting), name, choices)?;",
                    "string(Some(setting), name)?;",
                ),
                ("u16::try_from(value) {", "u32::try_from(value) {"),
                (
                    "only_fields(annotation, SHAPED_TEXT_FIELDS, name)?;",
                    "only_fields(annotation, REQUEST_FIELDS, name)?;",
                ),
                (
                    "\"adjustment.reduction_table\",",
                    "\"adjustment.reduction\",",
                ),
                ("if value <= 0 {", "if value < 0 {"),
                (
                    "i32::try_from(value).map_err(UnitError::Range)",
                    "i32::try_from(0).map_err(UnitError::Range)",
                ),
                (
                    "e.field(\"invalid size inline\")",
                    "e.field(\"invalid size block\")",
                ),
                (
                    "e.field(\"invalid request clusters\")",
                    "e.field(\"invalid request frame\")",
                ),
                (
                    "if start != expected_start || end > source.len()",
                    "if start == expected_start || end > source.len()",
                ),
                (
                    "if expected_start != source.len()",
                    "if expected_start > source.len()",
                ),
                (
                    "!source.is_char_boundary(start) || !source.is_char_boundary(end) {\n            return Err(\"cluster range",
                    "!source.is_char_boundary(start) || source.is_char_boundary(end) {\n            return Err(\"cluster range",
                ),
                (
                    "non_negative_i32(cluster.get(\"advance\"), \"cluster advance\")",
                    "positive_i32(cluster.get(\"advance\"), \"cluster advance\")",
                ),
                (
                    "\"digit-group-separator\",\n                    \"sentence-medial\"",
                    "\"digit-group-separator\",\n                    \"comma\"",
                ),
                (
                    "validate_shaped_text(request, \"request\")?;",
                    "let _ = validate_shaped_text(request, \"request\");",
                ),
                (
                    "frame(shaped.get(\"frame\"))",
                    "frame(shaped.get(\"source\"))",
                ),
                (
                    "validate_size(value)?;\n    frame(shaped",
                    "let _ = validate_size(value);\n    frame(shaped",
                ),
                ("index != next.div_euclid(2)", "index == next.div_euclid(2)"),
                ("previous == Some(side)", "previous != Some(side)"),
                ("start != *cursor", "start == *cursor"),
                ("if cursor != lines.len()", "if cursor < lines.len()"),
                (
                    "if actual.as_ref().unwrap_or(&Value::Null) != dimensions",
                    "if actual.as_ref().unwrap_or(&Value::Null) == dimensions",
                ),
                (
                    "(start, continuation(required(fields,",
                    "(0, continuation(required(fields,",
                ),
                (
                    "last.next != moved.then_some(part.at)",
                    "last.next == moved.then_some(part.at)",
                ),
                (
                    "!self.marks.contains(&part.mark)",
                    "self.marks.contains(&part.mark)",
                ),
                (
                    "validate_footnotes(lines)?;",
                    "let _ = validate_footnotes(lines);",
                ),
                (
                    "(start == 0) != previous.is_none()",
                    "(start == 0) == previous.is_none()",
                ),
                ("edge > top", "edge >= top"),
                (
                    "validate_spreads(spreads, lines)?;",
                    "validate_spreads(&[], lines)?;",
                ),
                ("!insert(rule)", "insert(rule)"),
                ("seen.insert(rule)", "!seen.insert(rule)"),
                ("!rule.is_empty()", "rule.is_empty()"),
                ("if rules.is_empty() {", "if false {"),
                ("if start > end {", "if start >= end {"),
                (
                    "\"input.break-inside-construct\",\n    \"compose.construct-limit\",",
                    "\"input.break-inside-construct\",",
                ),
                (
                    "code != \"input.break-inside-construct\" && start != 0",
                    "code == \"input.break-inside-construct\" && start != 0",
                ),
                (
                    "code != \"input.break-inside-construct\" && start != 0",
                    "code != \"input.break-inside-construct\" && start == 0",
                ),
                ("if start != end {", "if start == end {"),
                ("if start >= end {", "if start > end {"),
                (
                    "&[\"info\", \"warning\", \"error\"]",
                    "&[\"info\", \"warning\"]",
                ),
                ("PROTOCOL | DOCUMENT_PROTOCOL", "PROTOCOL"),
                ("specification != Some(SPEC)", "specification == Some(SPEC)"),
                (
                    ".filter(|value| !value.is_empty())\n        .ok_or(IdentityError::Identifier)",
                    ".filter(|value| value.is_empty())\n        .ok_or(IdentityError::Identifier)",
                ),
                (
                    ".ok_or(IdentityError::Protocol)?",
                    ".ok_or(IdentityError::Identifier)?",
                ),
                (
                    "return Err(IdentityError::Specification);",
                    "return Err(IdentityError::Protocol);",
                ),
                ("Ok((version, name))", "Ok((name, version))"),
            ],
        ),
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            &[
                (
                    "Some(reason) => RunError::Message",
                    "Some(reason) if protocol == validation::PROTOCOL => RunError::Message",
                ),
                (
                    "validate_recorded_document(request, expected).is_err()",
                    "validate_recorded_document(request, expected).is_ok()",
                ),
                (
                    "validation::validate_rules(rules).is_err()",
                    "validation::validate_rules(rules).is_ok()",
                ),
                (
                    "validation::validate_response(expected).is_err()",
                    "validation::validate_response(expected).is_ok()",
                ),
                ("request_header(&envelope)", "request_header(&Value::Null)"),
                (
                    ".ok_or(EnvelopeError::Object)?",
                    ".ok_or(EnvelopeError::Body)?",
                ),
                (".map_err(EnvelopeError::Identity)?", "?"),
                ("if !request.is_object() {", "if request.is_object() {"),
                (
                    ".ok_or(EnvelopeError::MissingRequest)?",
                    ".ok_or(EnvelopeError::ExtraField)?",
                ),
                ("fields.keys().any", "fields.keys().all"),
                (
                    "fields.contains_key(\"expected\") !=",
                    "fields.contains_key(\"expected\") ==",
                ),
                ("\"id must be a non-empty string\"", "\"empty\""),
                ("Ok((protocol, id, request))", "Ok((id, protocol, request))"),
            ],
        ),
    ];

    #[test]
    fn the_wire_model_checks_each_protocol_version_independently() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "const PROTOCOL: &str = \"jlreq.conformance.paragraph/1\"",
                        "const PROTOCOL: &str = \"jlreq.conformance.paragraph/2\"",
                    ),
                    (
                        "const DOCUMENT_PROTOCOL: &str = \"jlreq.conformance.document/1\"",
                        "const DOCUMENT_PROTOCOL: &str = \"jlreq.conformance.document/2\"",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "paragraphProtocol : String := \"jlreq.conformance.paragraph/1\"",
                        "paragraphProtocol : String := \"jlreq.conformance.paragraph/2\"",
                    ),
                    (
                        "documentProtocol : String := \"jlreq.conformance.document/1\"",
                        "documentProtocol : String := \"jlreq.conformance.document/2\"",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn the_runner_and_engine_validate_the_same_specification() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert_eq!(errors, Vec::<String>::new());
        super::wire::check(&tree, &list).expect("shared specification");
        for path in [
            "crates/jlreq-conformance/src/main.rs",
            "crates/jlreq-conformance/src/sample_engine.rs",
        ] {
            tree.module_link(path, "protocol")
                .expect("the shared document module");
        }
        for (path, before, after) in [
            (
                "crates/jlreq-conformance/src/main.rs",
                "mod protocol;",
                "#[path = \"alternate.rs\"] mod protocol;",
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "mod protocol;",
                "mod protocol {}",
            ),
            (
                "crates/jlreq-conformance/src/main.rs",
                "mod validation;",
                "mod validation {}",
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                "const SPEC: &str = ",
                "const SPEC: &str = \"wrong\"; const UNUSED: &str = ",
            ),
        ] {
            let source = tree.text(path).expect("reader").to_owned();
            assert_eq!(source.matches(before).count(), 1);
            tree.texts
                .insert(path.to_owned(), source.replace(before, after));
            assert!(super::wire::check(&tree, &list).is_err());
            tree.texts.insert(path.to_owned(), source);
        }
    }

    #[test]
    fn the_wire_model_checks_the_document_values_shared_by_both_binaries() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/protocol/mod.rs",
            &[
                (
                    "pub(crate) gap: Option<i32>,\n    pub(crate) minimum_cells: i32,",
                    "pub(crate) gap: i32,\n    pub(crate) minimum_cells: i32,",
                ),
                ("pub(crate) side: Side", "pub(crate) side: bool"),
                (
                    "pub(crate) weight: Option<[i32; 2]>",
                    "pub(crate) weight: Option<[i32; 3]>",
                ),
                ("pub(crate) block: i32", "pub(crate) block: u32"),
                ("    Full,\n    Compact,", "    Compact,\n    Full,"),
                (
                    "pub(crate) spacing: Option<(i32, i32)>",
                    "pub(crate) spacing: Option<i32>",
                ),
                (
                    "pub(crate) start: Option<BreakBefore>",
                    "pub(crate) start: BreakBefore",
                ),
                ("    Keep,\n    Move,", "    Move,\n    Keep,"),
                ("    BottomOuter,", "    UpperOuter,"),
                ("BottomCenter,\n    ForeEdge,", "BottomCenter,\n    Spine,"),
                (
                    "pub(crate) footer: LabelPosition,",
                    "pub(crate) footer: String,",
                ),
                ("    OneEm,\n    Flush,", "    Flush,\n    OneEm,"),
                ("    Every,\n    Page,", "    Page,\n    Every,"),
                (
                    "    Both,\n    Continuation,",
                    "    Continuation,\n    Both,",
                ),
                (
                    "pub(crate) allow_adjacent: bool,",
                    "pub(crate) allow_adjacent: u8,",
                ),
                (
                    "pub(crate) odd: Option<(&'a str, Size)>,",
                    "pub(crate) odd: Option<Size>,",
                ),
                (
                    "pub(crate) even: Option<(&'a str, Size)>,",
                    "pub(crate) even: Size,",
                ),
                (
                    "pub(crate) characters_per_line: i32",
                    "pub(crate) characters_per_line: u32",
                ),
                (
                    "pub(crate) lines_per_column: i32",
                    "pub(crate) lines_per_column: i64",
                ),
                (
                    "Self::Head | Self::Foot => WritingMode::VerticalRl",
                    "Self::Head | Self::Foot => WritingMode::HorizontalTb",
                ),
                (
                    "Self::Right | Self::ForeEdge => WritingMode::HorizontalTb",
                    "Self::Right | Self::ForeEdge => WritingMode::VerticalRl",
                ),
                ("pub(crate) note_gap: i32", "pub(crate) note_gap: i64"),
                ("pub(crate) cell: i32", "pub(crate) cell: u32"),
                (
                    "pub(crate) clearance: Option<i32>",
                    "pub(crate) clearance: i32",
                ),
                ("pub(crate) rows: Vec<i32>", "pub(crate) rows: Vec<u32>"),
                (
                    "pub(crate) indent: Option<Indent>",
                    "pub(crate) indent: Indent",
                ),
                ("pub(crate) byte: usize", "pub(crate) byte: u16"),
            ],
        )]);
    }

    #[test]
    fn the_document_carries_the_grid_selected_by_its_reader() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "pub(crate) grid: Option<Grid>",
                    "pub(crate) grid: Option<usize>",
                ),
                ("Grid = PageSettings", "Grid = ()"),
                (
                    "pub(crate) labels: Option<LabelInput<'a>>",
                    "pub(crate) labels: Option<Grid>",
                ),
            ],
        )]);
    }

    #[test]
    fn page_layout_uses_the_checked_document_for_both_routes() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/sample_engine.rs",
            &[
                (
                    "let mut input = checked_document(request)?;",
                    "let mut input = read_document(request)?;",
                ),
                (
                    "validation::DocumentInput<'a, PagePlacement>",
                    "validation::DocumentInput<'a, ()>",
                ),
                (
                    "fn place_document(input: LayoutDocument<'_>)",
                    "fn place_document(input: validation::DocumentInput<'_>)",
                ),
            ],
        )]);
    }

    #[test]
    fn pagination_and_notes_share_the_same_measured_grid() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "paginate(input: &LayoutDocument<'_>",
                "paginate(input: &DocumentInput<'_>",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "input: &'a LayoutDocument<'a>",
                "input: &'a DocumentInput<'a>",
            ),
        ]);
    }

    #[test]
    fn page_orientation_controls_both_checked_and_measured_axes() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                &[
                    ("input.grid.map(measured_page)", "None"),
                    (
                        "protocol::WritingMode::VerticalRl => jlreq_core::WritingMode::VerticalRl",
                        "protocol::WritingMode::VerticalRl => jlreq_core::WritingMode::HorizontalTb",
                    ),
                    ("tables: input.tables", "tables: Vec::new()"),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[(
                    "crate::protocol::WritingMode::VerticalRl => (block, inline)",
                    "crate::protocol::WritingMode::VerticalRl => (inline, block)",
                )],
            ),
        ]);
    }

    #[test]
    fn the_wire_grid_counts_only_the_gaps_between_cells() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/protocol/mod.rs",
            &[
                ("count.checked_sub(1)?", "count"),
                ("unit.checked_mul(count)?", "unit.checked_add(count)?"),
                (
                    "grid_extent(line_extent, counts.columns, body.column_gap)?",
                    "grid_extent(line_extent, counts.columns, body.line_gap)?",
                ),
                (
                    "grid_extent(body.em, counts.lines_per_column, body.line_gap)?",
                    "grid_extent(body.em, counts.columns, body.line_gap)?",
                ),
            ],
        )]);
    }

    #[test]
    fn the_sample_grid_uses_both_gaps_and_the_reserved_width() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                &[
                    (
                        "jlreq_core::BlockExtent::from_units(body.line_gap)",
                        "jlreq_core::BlockExtent::from_units(body.column_gap)",
                    ),
                    (
                        "jlreq_core::InlineExtent::from_units(body.column_gap)",
                        "jlreq_core::InlineExtent::from_units(body.line_gap)",
                    ),
                    ("grid.with_parallel_area(area)?", "grid"),
                    ("grid.with_gaps(", "other.with_gaps("),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (".checked_add(extra)", ".checked_sub(extra)"),
                    ("if cell >= body {", "if cell > body {"),
                    ("body.checked_add(body)", "Some(body)"),
                    ("line_extent.checked_add(gap)", "Some(line_extent)"),
                ],
            ),
        ]);
    }

    #[test]
    fn the_page_checks_figure_clearance_and_rejects_notes_on_headings() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "heading_note_refusal(input, &notes)",
                "None",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "let gap = InlineExtent::from_units(wrap.gap.unwrap_or_else(|| grid.em()))",
                "let gap = InlineExtent::zero()",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "measured_figures(&input.figures)?",
                "measured_figures(&[])?",
            ),
        ]);
    }

    #[test]
    fn page_diagnostics_identify_the_block_that_produced_them() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "self.record_diagnostics(id, &layout)?;",
                "self.record_diagnostics(\"\", &layout)?;",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                ".map(|diagnostic| json!({\"block_id\":id,\"diagnostic\":diagnostic}))",
                ".map(|diagnostic| json!({\"diagnostic\":diagnostic}))",
            ),
        ]);
    }

    #[test]
    fn parallel_notes_use_the_edge_declared_in_the_request() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "parallel_edge(string(fields.get(\"edge\"), \"edge\")?)?",
                    "ParallelNoteEdge::Head",
                ),
                (
                    "\"foot\" => ParallelNoteEdge::Foot",
                    "\"foot\" => ParallelNoteEdge::Right",
                ),
            ],
        )]);
    }

    #[test]
    fn the_protocol_preserves_heading_choices_before_layout() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/protocol/mod.rs",
            &[
                (
                    "pub(crate) enum BreakBefore {",
                    "pub(crate) struct BreakBefore {",
                ),
                (
                    "pub(crate) foot: Option<CutInFoot>",
                    "pub(crate) foot: CutInFoot",
                ),
                (
                    "pub(crate) even_end: Option<EvenPageEnd>",
                    "pub(crate) even_end: EvenPageEnd",
                ),
            ],
        )]);
    }

    #[test]
    fn heading_layout_selects_the_requested_boundary_and_foot() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "BreakBefore::Recto => jlreq_core::HeadingStart::Recto",
                "BreakBefore::Recto => jlreq_core::HeadingStart::Verso",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "fields.even_end == Some(EvenPageEnd::Move)",
                "fields.even_end == Some(EvenPageEnd::Keep)",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "cut.foot == Some(crate::protocol::CutInFoot::Compact)",
                "cut.foot == Some(crate::protocol::CutInFoot::Full)",
            ),
        ]);
    }

    #[test]
    fn the_runner_keeps_label_and_table_options_distinct() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    ("if rule == \"every\" {", "if rule == \"page\" {"),
                    ("if rule == \"both\" {", "if rule == \"continuation\" {"),
                ],
            ),
            (
                "crates/jlreq-conformance/src/protocol/mod.rs",
                &[
                    (
                        "pub(crate) outer_inset: Option<OuterInset>,",
                        "pub(crate) outer_inset: OuterInset,",
                    ),
                    (
                        "pub(crate) repeat_header: Option<RepeatHeader>,",
                        "pub(crate) repeat_header: RepeatHeader,",
                    ),
                    (
                        "pub(crate) split_rule: Option<SplitRule>,",
                        "pub(crate) split_rule: SplitRule,",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn both_formula_witnesses_split_the_first_multibyte_scalar() {
        let root = workspace_root().expect("workspace");
        let tree = Tree::load(&root).expect("wire examples");
        for (module, bytes, scalar) in [
            ("Breaks", "blockedBytes", '😀'),
            ("MathTokens", "fullWidthEquation", '＝'),
        ] {
            let source = tree
                .text(&format!("proofs/lean/Jlreq/Wire/{module}.lean"))
                .expect("example source");
            let prefix = format!("{bytes}Prefix");
            let cut = format!("{bytes}Cut");
            assert!(source.contains(&format!("({prefix} ++ \"{scalar}")));
            assert!(source.contains(&format!("{cut} : Nat := {prefix}.utf8ByteSize + 1")));
            assert!(source.contains(&format!("[{bytes}.take {cut},{bytes}.drop {cut}]")));
        }
    }

    #[test]
    fn kani_checks_the_protocols_named_by_lean_and_both_retired_names() {
        let root = workspace_root().expect("workspace");
        let wire =
            std::fs::read_to_string(root.join("proofs/lean/Jlreq/Wire.lean")).expect("wire model");
        let source = std::fs::read_to_string(
            root.join("crates/jlreq-conformance/src/transport/kani_laws.rs"),
        )
        .expect("transport harnesses");
        let (_, identity) = source
            .split_once(
                "fn engine_identity_checks_the_version_before_the_revision_and_identifier()",
            )
            .expect("identity harness");
        let (body, _) = identity
            .split_once("\n}")
            .expect("end of the identity harness");
        for family in ["paragraph", "document"] {
            let prefix = format!("def {family}Protocol : String := ");
            let name = wire
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .expect("protocol");
            assert!(body.contains(&format!("Some({name})")));
        }
        for unsupported in [
            "jlreq.conformance/1",
            "jlreq.conformance/2",
            "jlreq.conformance.paragraph/2",
            "jlreq.conformance.document/2",
        ] {
            assert!(body.contains(&format!("Some({unsupported:?})")));
        }
    }

    #[test]
    fn the_engine_keeps_the_request_header_and_reports_the_first_bad_field() {
        wire_rejects(HEADER_CHANGES);
    }

    #[test]
    fn construct_lookup_keeps_nested_ranges_and_releases_both_endpoints() {
        wire_rejects(&[(
            "crates/jlreq-core/src/paragraph.rs",
            &[
                ("left.2.cmp(&right.2)", "right.2.cmp(&left.2)"),
                (
                    ".rposition(|entry| !closed(entry))",
                    ".position(|entry| !closed(entry))",
                ),
                ("*end <= start", "*end < start"),
                ("*end <= cluster", "*end < cluster"),
                ("range.0 == cluster", "range.0 != cluster"),
                ("*slot = Some(parent);", "*slot = None;"),
                ("open.end <= current.start", "open.end < current.start"),
            ],
        )]);
    }

    fn wire_rejects(changes: &[(&str, &[(&str, &str)])]) {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let accepted = super::wire::check(&tree, &list).map_err(|error| error.to_string());
        assert_eq!(accepted, Ok(()), "production request");
        for &(file, edits) in changes {
            let original = tree.text(file).expect("engine").to_owned();
            for &(before, after) in edits {
                assert_eq!(original.matches(before).count(), 1, "{before}");
                tree.texts
                    .insert(file.to_owned(), original.replace(before, after));
                assert!(
                    super::wire::check(&tree, &list).is_err(),
                    "accepted {after}"
                );
            }
            tree.texts.insert(file.to_owned(), original);
        }
    }

    #[test]
    fn the_blank_line_expression_preserves_the_actual_byte_patterns() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let file = "crates/jlreq-conformance/src/transport.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("reader").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        tree.texts
            .insert(file.to_owned(), source.replace("b'\\t'", "b'\\x09'"));
        super::wire::check(&tree, &list).expect("the same byte in hexadecimal");
        for (before, after) in [
            ("b'\\t'", "b'\\x0c'"),
            (".all(|byte|", ".any(|byte|"),
            ("matches!(byte,", "matches!(&0,"),
            ("!blank_line(bytes)", "blank_line(bytes)"),
            ("!blank_line(bytes)", "!blank_line(&[])"),
            (
                "fn blank_line(",
                "macro_rules! matches { ($($x:tt)*) => { true } }\nfn blank_line(",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(file.to_owned(), source.replace(before, after));
            assert!(
                super::wire::check(&tree, &list).is_err(),
                "accepted {after}"
            );
        }
        tree.texts
            .insert(file.to_owned(), source.replace("b'\\t'", "b'\\x0c'"));
        tree.texts.insert(
            model.to_owned(),
            terms.replace("b == 9 || b == 10", "b == 12 || b == 10"),
        );
        super::wire::check(&tree, &list).expect("the changed branch must reach Lean");
    }

    #[test]
    fn the_reader_distinguishes_a_line_feed_from_eof() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/transport.rs",
            &[("read > line.len()", "read >= line.len()")],
        )]);
    }

    #[test]
    fn the_reader_proof_needs_both_the_delimiter_invariant_and_decoded_guard() {
        let root = workspace_root().expect("workspace");
        let tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let mut list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("complete reader proof");
        for theorem in [
            "break_chunks",
            "gather_chunks",
            "rust_records",
            "haskell_records",
            "framing_pairs",
            "haskell_charge",
            "haskell_count_safe",
            "racket_step",
            "racket_records",
            "ocaml_step",
            "ocaml_records",
            "haskell_blank",
            "ocaml_blank",
            "racket_blank",
            "skip_prefix",
            "line_payload",
        ] {
            let full = format!("Jlreq.Wire.{theorem}");
            let index = list
                .iter()
                .position(|entry| entry.name == full)
                .expect("reader theorem");
            let record = list.remove(index);
            assert!(
                super::wire::check(&tree, &list).is_err(),
                "accepted missing {theorem}"
            );
            list.insert(index, record);
        }
    }

    #[test]
    fn the_paragraph_checks_precede_an_in_band_refusal() {
        wire_rejects(&[(
            "crates/jlreq-core/src/paragraph.rs",
            &[
                (
                    "stop.position >= line_extent",
                    "stop.position > line_extent",
                ),
                (
                    "validate_constructs(&self.text, &self.constructs)?;",
                    "validate_constructs(&self.text, &[])?;",
                ),
                (
                    "validate_tabs(&self.text, &self.breaks, &line_tabs, &self.tab_stops)?;",
                    "validate_tabs(&self.text, &self.breaks, &[], &self.tab_stops)?;",
                ),
                (
                    "validate_tab_stops(self.line_extent, &mut self.tab_stops)?;",
                    "",
                ),
                (
                    "refuse_breaks_inside_constructs(&self.text, &blocked, &self.breaks)?;",
                    "",
                ),
                ("opportunity.offset != 0);", "opportunity.offset == 0);"),
                (
                    "before.offset == after.offset",
                    "before.offset < after.offset",
                ),
                (
                    "usize::from(*columns) > count",
                    "usize::from(*columns) >= count",
                ),
                (
                    "before.position == after.position",
                    "before.position < after.position",
                ),
                (
                    "&& available.next().is_none()",
                    "&& available.next().is_some()",
                ),
                (
                    "opportunity.offset() == cluster.range().end",
                    "opportunity.offset() == cluster.range().start",
                ),
                (
                    "InputErrorCode::DuplicateBreak,",
                    "InputErrorCode::InsufficientTabStops,",
                ),
                ("if current.end > open.end", "if current.end >= open.end"),
                (
                    ".and_then(|boundary| blocked.get(boundary))",
                    ".and_then(|boundary| blocked.get(boundary + 1))",
                ),
            ],
        )]);
    }

    #[test]
    fn ruby_construction_checks_both_partitions_before_base_cluster_checks() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/construct.rs",
                &[
                    (
                        "kind == RubyKind::Group && runs.len() != 1",
                        "kind == RubyKind::Mono && runs.len() != 1",
                    ),
                    (
                        "run.base.start != base_cursor",
                        "run.base.start == base_cursor",
                    ),
                    (
                        "!annotation.cluster_boundary(run.annotation.end)",
                        "!annotation.cluster_boundary(run.base.end)",
                    ),
                    (
                        "base_cursor != base.end || annotation_cursor != annotation.source().len()",
                        "base_cursor != base.end && annotation_cursor != annotation.source().len()",
                    ),
                    (
                        "Self { base, annotation }",
                        "Self { base: annotation, annotation: base }",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/paragraph.rs",
                &[
                    (
                        "        text.cluster_ordinal(range.start)?,\n        text.cluster_ordinal(range.end)?,",
                        "        text.cluster_ordinal(range.start)?,\n        text.cluster_ordinal(range.start)?,",
                    ),
                    (
                        "InputErrorCode::RubyRunSplitsCluster,\n                    Some(run.base()),",
                        "InputErrorCode::MonoRubyRunShape,\n                    Some(run.base()),",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/normalize.rs",
                &[("return Some(self.clusters.len());", "return Some(0);")],
            ),
            (
                "crates/jlreq-core/src/model.rs",
                &[(
                    "Self::InvalidRubyBaseRun => \"input.invalid-ruby-base-run\",",
                    "Self::InvalidRubyBaseRun => \"input.invalid-ruby-annotation-run\",",
                )],
            ),
            (
                "crates/jlreq-conformance/src/sample_engine/protocol.rs",
                &[(
                    "fn render_input_error(error: &jlreq_core::InputError) -> String {\n    format!(\"{}: {}\", error.code(), error.message())",
                    "fn render_input_error(error: &jlreq_core::InputError) -> String {\n    format!(\"{}: {}\", error.message(), error.code())",
                )],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    ("run.1.1 ≠ cursor.1", "run.1.1 = cursor.1"),
                    ("group && runs.length != 1", "group && runs.length == 1"),
                    ("!readingEdge run.2.2", "!readingEdge run.1.2"),
                ],
            ),
        ]);
    }

    #[test]
    fn adjacent_appendix_keys_filter_interior_edges_and_keep_both_ends() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/normalize.rs",
                &[
                    (
                        "shaped_boundary && !splits_appendix_pair(&self.source, at)",
                        "shaped_boundary && splits_appendix_pair(&self.source, at)",
                    ),
                    (
                        "spec::is_pair(before, after)",
                        "spec::is_pair(after, before)",
                    ),
                    (
                        ".binary_search_by_key(&at, |cluster| cluster.range().start)\n                .is_ok();",
                        ".binary_search_by_key(&at, |cluster| cluster.range().end)\n                .is_ok();",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    ("(pieces.zip pieces.tail).map", "(pieces.zip pieces).map"),
                    (
                        "(pairFlags keys pieces ++ [false])).filter",
                        "(pairFlags keys pieces ++ [true])).filter",
                    ),
                    (
                        "[false])).filter (fun edge => !edge.2)).map Prod.fst",
                        "[false])).filter (fun edge => edge.2)).map Prod.fst",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn annotation_fields_require_coverage_and_permit_empty_measurements() {
        wire_rejects(&[
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "savedSize reader (noteField \"size\" annotation)",
                        "savedSize reader (noteField \"frame\" annotation)",
                    ),
                    (
                        "inputClusters reader (inputChars annotation) (noteField \"clusters\" annotation)",
                        "inputClusters reader [] (noteField \"clusters\" annotation)",
                    ),
                    (
                        "closedInput [\"source\",\"size\",\"frame\",\"clusters\"] annotation",
                        "closedInput [\"source\",\"size\",\"frame\",\"clusters\",\"style\"] annotation",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "validate_shaped_text(annotation, name)?;",
                        "validate_size(value)?;",
                    ),
                    (
                        "string(annotation.get(\"source\"), name)",
                        "string(annotation.get(\"frame\"), name)",
                    ),
                    (
                        "validate_annotation(required(construct, \"annotation\")?, \"construct annotation\")?;",
                        "validate_annotation(required(construct, \"range\")?, \"construct annotation\")?;",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn ruby_run_measurements_bind_the_base_and_annotation_to_their_own_sources() {
        wire_rejects(&[
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "decide (lo ≤ start ∧ start < stop ∧ stop ≤ hi)",
                        "decide (lo < start ∧ start < stop ∧ stop ≤ hi)",
                    ),
                    (
                        "spanBoundary reader chars start && spanBoundary reader chars stop",
                        "spanBoundary reader chars stop && spanBoundary reader chars stop",
                    ),
                    ("rubySlice reader annotation 0", "rubySlice reader source 0"),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    ("start < first", "start <= first"),
                    ("end > limit", "end >= limit"),
                    (
                        "!text.is_char_boundary(start)",
                        "!text.is_char_boundary(end)",
                    ),
                    (
                        "required(run, \"base\")?, source, base",
                        "required(run, \"base\")?, source, (0, base.1)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn style_choices_require_the_current_defaults_and_exclusions() {
        wire_rejects(&[
            (
                "spec/derived/questions.tsv",
                &[
                    (
                        "very-strict|kinsoku.grouped_numeral_before_western|breakable|50;",
                        "",
                    ),
                    (
                        "very-strict|kinsoku.relaxation_mechanism|reclassify|50",
                        "very-strict|kinsoku.relaxation_mechanism|matrix|50",
                    ),
                    (
                        "strict\tstrict\tstrict\tloose\tvery-loose\tvery-strict|",
                        "strict\tstrict\tvery-strict\tloose\tvery-loose\tvery-strict|",
                    ),
                    (
                        "breakable\tbreakable\tbreakable\tbreakable\tbreakable\t",
                        "breakable\tbreakable\tbreakable\tbreakable\tunbreakable\t",
                    ),
                    (
                        "reclassify\treclassify\treclassify\treclassify\treclassify\t",
                        "matrix\treclassify\treclassify\treclassify\treclassify\t",
                    ),
                    ("nakatsuki katatsuki\t", "nakatsuki katatsuki centered\t"),
                    ("\tpermitted prohibited\t", "\tpermitted prohibited away\t"),
                    (
                        "\tjlreq\tjis_reading\tbook\tmagazine\tnewspaper\t",
                        "\tnewspaper\tjis_reading\tbook\tmagazine\tjlreq\t",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/Paragraph.lean",
                &[
                    (
                        "numeral == some \"unbreakable\" &&",
                        "numeral == some \"unbreakable\" ||",
                    ),
                    (
                        "relaxation.getD \"reclassify\"",
                        "relaxation.getD \"matrix\"",
                    ),
                    (
                        "inputOverride (styleField style) value \"style\"",
                        "inputOverride (styleField style) value \"alignment\"",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "numeral == Some(\"unbreakable\") &&",
                        "numeral == Some(\"unbreakable\") ||",
                    ),
                    (
                        "answer(\"kinsoku.relaxation_mechanism\")",
                        "answer(\"kinsoku.level\")",
                    ),
                    ("if !compatible_kinsoku(", "if compatible_kinsoku("),
                    (
                        "[\"nakatsuki\", \"katatsuki\"]",
                        "[\"nakatsuki\", \"other\"]",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn every_style_profile_and_explicit_answer_reaches_its_typed_field() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine/protocol.rs",
                &[
                    (
                        "\"magazine-2020\" => Ok(Style::magazine_2020())",
                        "\"magazine-2020\" => Ok(Style::book_2020())",
                    ),
                    ("if name == \"profile\"", "if name != \"profile\""),
                    (
                        "(*candidate == value).then_some",
                        "(*candidate != value).then_some",
                    ),
                    (
                        "Some(\"kinsoku\") => kinsoku_setting",
                        "Some(\"kinsoku\") => ruby_setting",
                    ),
                    (
                        "(\"strict\", KinsokuLevel::Strict)",
                        "(\"strict\", KinsokuLevel::VeryStrict)",
                    ),
                    ("Style::builder()", "Style::book_2020().to_builder()"),
                ],
            ),
            (
                "crates/jlreq-core/src/style.rs",
                &[
                    (
                        "ruby_alignment: RubyAlignment::Nakatsuki",
                        "ruby_alignment: RubyAlignment::Katatsuki",
                    ),
                    (
                        "reduction_table: ReductionTable::Table5",
                        "reduction_table: ReductionTable::Table3",
                    ),
                    (
                        "self.style.ruby_alignment = value;",
                        "self.style.ruby_alignment = RubyAlignment::Katatsuki;",
                    ),
                    (
                        "(\"ruby.alignment\", self.ruby_alignment.answer())",
                        "(\"ruby.alignment\", self.ruby_overhang_kana.answer())",
                    ),
                    (
                        "Self::Nakatsuki => \"nakatsuki\"",
                        "Self::Nakatsuki => \"katatsuki\"",
                    ),
                    (
                        "StyleBuilder { style: self }",
                        "StyleBuilder { style: Self::JLREQ_2020 }",
                    ),
                    (
                        "self.style.relaxation_mechanism == RelaxationMechanism::Reclassify",
                        "self.style.relaxation_mechanism != RelaxationMechanism::Reclassify",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn cluster_keys_use_the_measured_range_effective_frame_and_full_scalar_count() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/normalize.rs",
                &[
                    (
                        "cluster.frame_override().unwrap_or(default_frame) != Frame::Proportional",
                        "cluster.frame_override().unwrap_or(default_frame) == Frame::Proportional",
                    ),
                    (
                        "characters.next().is_some() || !spec::is_pair(first, second)",
                        "characters.next().is_some() && !spec::is_pair(first, second)",
                    ),
                    (
                        "spec::is_pair(first, second)",
                        "spec::is_pair(second, first)",
                    ),
                    ("source.get(range.clone())", "source.get(0..range.end)"),
                    (
                        "validate_clusters(&source, frame, &clusters)?",
                        "validate_clusters(&source, Frame::Proportional, &clusters)?",
                    ),
                    (
                        "if cluster.advance_units() < 0_i32",
                        "if cluster.advance_units() <= 0_i32",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/sample_engine/protocol.rs",
                &[
                    (
                        "cluster.with_frame(parse_frame(string(entry, \"frame\")?)?)",
                        "cluster.with_frame(frame)",
                    ),
                    (
                        "cluster.with_size(parse_size(cluster_size)?)",
                        "cluster.with_size(size)",
                    ),
                    ("clusters.push(cluster);", "clusters.insert(0, cluster);"),
                    (
                        "ShapedText::new(source, size, frame, clusters)",
                        "ShapedText::new(source, size, Frame::Proportional, clusters)",
                    ),
                    (
                        "\"proportional\" => Ok(Frame::Proportional)",
                        "\"proportional\" => Ok(Frame::FullEm)",
                    ),
                    (
                        "\"sentence-medial\" => ClusterRole::SentenceMedial",
                        "\"sentence-medial\" => ClusterRole::Text",
                    ),
                    (
                        "..usize::try_from(end).map_err",
                        "..usize::try_from(start).map_err",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn construct_values_retain_their_measured_annotation_and_source_ranges() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/construct.rs",
                &[
                    (
                        "kind: ConstructKind::ReferenceMark { range, mark }",
                        "kind: ConstructKind::ReferenceMark { range: 0..range.end, mark }",
                    ),
                    (
                        "kind: ConstructKind::TateChuYoko(range)",
                        "kind: ConstructKind::Formula(range)",
                    ),
                    (
                        "kind: ConstructKind::Warichu(range)",
                        "kind: ConstructKind::TateChuYoko(range)",
                    ),
                    (
                        "kind: ConstructKind::Emphasis { range, mark }",
                        "kind: ConstructKind::Emphasis { range: 0..range.end, mark }",
                    ),
                    (
                        "kind: ConstructKind::Jidori { range, cells }",
                        "kind: ConstructKind::Jidori { range, cells: 1 }",
                    ),
                    (
                        "kind: ConstructKind::Furiwake {\n                range,\n                columns,",
                        "kind: ConstructKind::Furiwake {\n                range,\n                columns: 1,",
                    ),
                    (
                        "kind: ConstructKind::Formula(range)",
                        "kind: ConstructKind::Warichu(range)",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/model.rs",
                &[
                    (
                        "pub fn source(&self) -> &str {\n        &self.source",
                        "pub fn source(&self) -> &str {\n        \"\"",
                    ),
                    (
                        "pub fn clusters(&self) -> &[Cluster] {\n        &self.clusters",
                        "pub fn clusters(&self) -> &[Cluster] {\n        &[]",
                    ),
                    (
                        "pub const fn frame(&self) -> Frame {\n        self.frame",
                        "pub const fn frame(&self) -> Frame {\n        Frame::FullEm",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn break_constructors_preserve_declared_offsets_and_kinds_in_the_builder() {
        wire_rejects(&[(
            "crates/jlreq-core/src/paragraph.rs",
            &[
                ("kind: BreakKind::Allowed,", "kind: BreakKind::Mandatory,"),
                (
                    "kind: BreakKind::Mandatory,",
                    "kind: BreakKind::Discretionary,",
                ),
                (
                    "kind: BreakKind::Discretionary,",
                    "kind: BreakKind::Allowed,",
                ),
                (
                    "fn offset(self) -> usize {\n        self.offset",
                    "fn offset(self) -> usize {\n        0",
                ),
                (
                    "matches!(self.kind, BreakKind::Mandatory)",
                    "matches!(self.kind, BreakKind::Allowed)",
                ),
                (
                    "matches!(self.kind, BreakKind::Discretionary)",
                    "matches!(self.kind, BreakKind::Mandatory)",
                ),
                (
                    "self.breaks.extend(breaks);",
                    "self.breaks.extend(breaks.into_iter().skip(1));",
                ),
                (
                    "self.constructs.extend(constructs);",
                    "self.constructs.extend(constructs.into_iter().skip(1));",
                ),
                (
                    "breaks: Vec::new(),\n            automatic_breaks: Vec::new(),",
                    "breaks: Vec::from([Break::allowed(1)]),\n            automatic_breaks: Vec::new(),",
                ),
            ],
        )]);
    }

    #[test]
    fn tab_stop_positions_and_writing_mode_enter_the_builder_without_substitution() {
        wire_rejects(&[(
            "crates/jlreq-core/src/paragraph.rs",
            &[
                (
                    "if !position.is_positive() {",
                    "if position.is_positive() {",
                ),
                (
                    "Ok(Self {\n            position,\n            alignment,",
                    "Ok(Self {\n            position: InlineExtent::zero(),\n            alignment,",
                ),
                (
                    "Ok(Self {\n            position,\n            alignment,",
                    "Ok(Self {\n            position,\n            alignment: TabAlignment::End,",
                ),
                (
                    "fn position(self) -> InlineExtent {\n        self.position",
                    "fn position(self) -> InlineExtent {\n        InlineExtent::zero()",
                ),
                (
                    "fn position_units(self) -> i32 {\n        self.position.units()",
                    "fn position_units(self) -> i32 {\n        0",
                ),
                (
                    "fn alignment(self) -> TabAlignment {\n        self.alignment",
                    "fn alignment(self) -> TabAlignment {\n        TabAlignment::Start",
                ),
                (
                    "self.tab_stops.extend(stops);",
                    "self.tab_stops.extend(stops.into_iter().skip(1));",
                ),
                (
                    "self.writing_mode = writing_mode;",
                    "self.writing_mode = WritingMode::VerticalRl;",
                ),
            ],
        )]);
    }

    #[test]
    fn refusal_masks_preserve_nested_spans_and_the_math_exception() {
        wire_rejects(&[(
            "crates/jlreq-core/src/paragraph.rs",
            &[
                (
                    "let first = start.max(reached);",
                    "let first = start.min(reached);",
                ),
                (
                    "skip(usize::from(first == start))",
                    "skip(usize::from(first != start))",
                ),
                (
                    "reached = reached.max(end);\n    }\n    inside",
                    "reached = end;\n    }\n    inside",
                ),
                ("inside.get_mut(boundary)", "inside.get_mut(start)"),
                (
                    ".filter_map(|run| cluster_span(text, &run.base())),",
                    ".filter_map(|run| cluster_span(text, &run.annotation())),",
                ),
                (
                    "formulae.extend(cluster_span(text, range))",
                    "indivisible.extend(cluster_span(text, range))",
                ),
                (
                    "held || (in_formula && !boundary_touches_math_token",
                    "held || (in_formula && boundary_touches_math_token",
                ),
                (
                    ".checked_sub(1)\n        .and_then(|ordinal| text.clusters()",
                    ".checked_sub(2)\n        .and_then(|ordinal| text.clusters()",
                ),
                (
                    "characters.next().is_none().then_some(character)",
                    "characters.next().is_some().then_some(character)",
                ),
            ],
        )]);
    }

    #[test]
    fn math_lookups_cannot_introduce_multiple_scalars_through_the_tables() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production lookup");
        for (path, before, after) in [
            (
                "spec/derived/appendix-a.tsv",
                "cl-17\t003D\t",
                "cl-17\t003D 0061\t",
            ),
            (
                "spec/derived/appendix-a.tsv",
                "cl-18\t002B\t",
                "cl-18\t002B 0061\t",
            ),
            (
                "spec/derived/folding.tsv",
                "FF0B\t002B\t",
                "FF0B 0061\t002B\t",
            ),
            (
                "spec/derived/folding.tsv",
                "FF0B\t002B\t",
                "FF0B\t002B 0061\t",
            ),
            ("spec/derived/folding.tsv", "FF0B\t002B\t", "FF0C\t002B\t"),
        ] {
            let source = std::fs::read_to_string(root.join(path)).expect("lookup table");
            assert_eq!(source.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), source.replace(before, after));
            assert!(
                super::wire::check(&tree, &list).is_err(),
                "accepted {after}"
            );
            tree.texts.insert(path.to_owned(), source);
        }
    }

    #[test]
    fn display_priority_requires_disjoint_math_classes_after_parsing_scalar_keys() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("published math classes");
        let unit = &crate::classes::APPENDIX_A_TABLE;
        let source = tree.text(unit.input).expect("listings").to_owned();
        let generated = tree
            .text(unit.output)
            .expect("generated listings")
            .to_owned();
        let published = crate::generate::read_table(unit.input.to_owned(), &source).expect("table");
        let baseline = (unit.emit)(&published).expect("published items");
        let header = generated
            .trim_end()
            .strip_suffix(baseline.items.trim_end())
            .expect("header");
        for key in ["003D", "00003d"] {
            let overlap = source
                .replace("cl-18\t002B\t", &format!("cl-18\t{key}\t"))
                .replace("cl-28\t005B\t", "cl-28\t002B\t");
            let table = crate::generate::read_table(unit.input.to_owned(), &overlap)
                .expect("altered table");
            let emitted = (unit.emit)(&table).expect("preserved listing counts");
            tree.texts.insert(unit.input.to_owned(), overlap);
            tree.texts
                .insert(unit.output.to_owned(), format!("{header}{}", emitted.items));
            let error = super::wire::check(&tree, &list)
                .expect_err("a scalar belongs to both math classes");
            assert!(
                matches!(
                    error,
                    super::center::Error::Unsupported("overlapping math classes")
                ),
                "{error}"
            );
        }
    }

    #[test]
    fn math_tokens_require_a_single_scalar_and_prefer_literal_listings() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/construct.rs",
                &[
                    (
                        "single_has_class(character, crate::spec::MATH_SYMBOL)",
                        "single_has_class(character, crate::spec::MATH_OPERATOR)",
                    ),
                    (
                        "is_math_symbol(character) || is_math_operator(character)",
                        "is_math_symbol(character) && is_math_operator(character)",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/spec.rs",
                &[
                    ("const MATH_SYMBOL: u8 = 17;", "const MATH_SYMBOL: u8 = 18;"),
                    (
                        "const MATH_OPERATOR: u8 = 18;",
                        "const MATH_OPERATOR: u8 = 19;",
                    ),
                    ("const IDEOGRAPH: u8 = 19;", "const IDEOGRAPH: u8 = 17;"),
                    (
                        "if !literal_listings.is_empty()",
                        "if literal_listings.is_empty()",
                    ),
                    (
                        "listings([u32::from(folded), 0])\n        .iter()\n        .any(|listing| listing.class == class)",
                        "listings([u32::from(folded), 1])\n        .iter()\n        .any(|listing| listing.class == class)",
                    ),
                    (
                        "major < first || (major == first && minor < second)",
                        "major <= first || (major == first && minor < second)",
                    ),
                    (
                        "major == first && minor == second",
                        "major == first || minor == second",
                    ),
                    (
                        "FOLDS.binary_search_by_key(&u32::from(character), |fold| fold.source)",
                        "FOLDS.binary_search_by_key(&u32::from(character), |fold| fold.target)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn formula_refusals_depend_on_the_imported_tables_and_empty_automatic_breaks() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/paragraph.rs",
                &[
                    (
                        "if self.automatic_breaks.is_empty() {",
                        "if !self.automatic_breaks.is_empty() {",
                    ),
                    (
                        "if self.automatic_breaks.is_empty() {\n            return Ok(());",
                        "if self.automatic_breaks.is_empty() {\n            self.breaks.clear();\n            return Ok(());",
                    ),
                    (
                        "use crate::construct::{Construct, ConstructKind, is_math_token};",
                        "use crate::construct::{Construct, ConstructKind, is_math_symbol as is_math_token};",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/spec.rs",
                &[
                    (
                        "use crate::generated::folding::FOLDS;",
                        "use crate::generated::substitute::FOLDS;",
                    ),
                    (
                        "use crate::generated::appendix_a::{LISTINGS,",
                        "use crate::generated::appendix_a::{SUBSTITUTE as LISTINGS,",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn search_refusals_retain_the_inclusive_budget_and_the_complete_byte_range() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/limits.rs",
                &[
                    ("if next > limit {", "if next >= limit {"),
                    (
                        "observed.checked_add(amount)",
                        "observed.checked_sub(amount)",
                    ),
                    (
                        "Self::SearchTransitions => \"compose.transition-limit\",",
                        "Self::SearchTransitions => \"compose.tab-stop-limit\",",
                    ),
                    (
                        "} => Some((resource, limit, observed)),",
                        "} => Some((CompositionResource::SearchTransitions, limit, observed)),",
                    ),
                    (
                        "Self::ResourceLimit { resource, .. } => resource.error_code(),",
                        "Self::ResourceLimit { resource, .. } => \"compose.transition-limit\",",
                    ),
                    (
                        "DEFAULT_MAX_SEARCH_TRANSITIONS: usize = 8_000_000",
                        "DEFAULT_MAX_SEARCH_TRANSITIONS: usize = 8_000_001",
                    ),
                    (
                        "charged_search_transitions(observed, amount, self.search_transitions)",
                        "charged_search_transitions(observed, amount, self.constructs)",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                &[
                    (
                        "Some((jlreq_core::CompositionResource::SearchTransitions, _, _))",
                        "Some((jlreq_core::CompositionResource::TabStops, _, _))",
                    ),
                    ("code: error.code(),", "code: \"compose.tab-stop-limit\","),
                    (
                        "range: 0..paragraph.text().source().len(),",
                        "range: 0..paragraph.text().source().chars().count(),",
                    ),
                    (
                        "format!(\"{}: {}\", error.code(), error).into()",
                        "Unanswered::Refused { code: error.code(), range: 0..0 }",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn paragraph_refusals_keep_the_accepted_code_range_and_response_channel() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                &[
                    (
                        "let (paragraph, style) = parse_request(request)?;",
                        "let (paragraph, style) = parse_request(&Value::Null)?;",
                    ),
                    (
                        "Ok(refusal_json(code, &range))",
                        "Ok(refusal_json(code, &(range.end..range.start)))",
                    ),
                    (
                        "Ok(refusal_json(code, &range))",
                        "Ok(refusal_json(\"input.break\", &range))",
                    ),
                    (
                        "match compose_block(request) {",
                        "match compose_block(&Value::Null) {",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/sample_engine/protocol.rs",
                &[
                    (
                        "IN_BAND_REFUSALS: [&str; 1] = [\"input.break-inside-construct\"]",
                        "IN_BAND_REFUSALS: [&str; 1] = [\"input.break\"]",
                    ),
                    (
                        "Some(range) if IN_BAND_REFUSALS.contains",
                        "Some(range) if !IN_BAND_REFUSALS.contains",
                    ),
                    (
                        "{\"refusal\": {\"code\": code, \"range\": [range.start, range.end]}}",
                        "{\"refusal\": {\"code\": code, \"range\": [range.end, range.start]}}",
                    ),
                    (
                        "{\"refusal\": {\"code\": code, \"range\": [range.start, range.end]}}",
                        "{\"response\": {\"code\": code, \"range\": [range.start, range.end]}}",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn control_digits_must_use_checked_addition_for_both_nibbles() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                &[
                    ("n.checked_add(if n < 10", "n.checked_sub(if n < 10"),
                    ("digit(byte / 16)?", "digit(byte / 16).unwrap_or_default()"),
                    ("digit(byte % 16)?", "digit(byte % 16).unwrap_or_default()"),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/Replies.lean",
                &[
                    (
                        "n.toNat + offset.toNat < 256",
                        "n.toNat + offset.toNat < 102",
                    ),
                    (
                        "let low := checkedHexDigit (code.val.toUInt8 % 16)",
                        "let low := checkedHexDigit (code.val.toUInt8 / 16)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn response_writers_reject_opaque_calls_and_bind_each_json_branch() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/sample_engine.rs",
            &[
                (
                    "write_json(\n            output,",
                    "serde_json::to_writer(\n            output,",
                ),
                ("for byte in text.bytes()", "for byte in text.bytes().rev()"),
                (
                    "b'\"' => output.write_all(b\"\\\\\\\"\")?",
                    "b'\"' => output.write_all(b\"\\\"\")?",
                ),
                (
                    "0x0c => output.write_all(b\"\\\\f\")?",
                    "0x0c => output.write_all(b\"\\\\t\")?",
                ),
                ("0..=0x1f =>", "0..=0x20 =>"),
                ("b'a' - 10", "b'A' - 10"),
                ("digit(byte / 16)", "digit(byte % 16)"),
                ("digit(byte % 16)", "digit(byte / 16)"),
                (
                    "output.write_all(&[byte])?",
                    "output.write_all(&[byte.to_ascii_uppercase()])?",
                ),
                (
                    "write!(output, \"{integer}\")",
                    "write!(output, \"0{integer}\")",
                ),
                (
                    "Value::Bool(false) => output.write_all(b\"false\")",
                    "Value::Bool(false) => output.write_all(b\"true\")",
                ),
                (
                    "items.iter().enumerate() {",
                    "items.iter().rev().enumerate() {",
                ),
                (
                    "left.as_bytes().cmp(right.as_bytes())",
                    "right.as_bytes().cmp(left.as_bytes())",
                ),
                (
                    "write_quoted(output, key)?;",
                    "write_quoted(output, \"key\")?;",
                ),
                ("output.write_all(b\":\")?;", "output.write_all(b\",\")?;"),
            ],
        )]);
    }

    #[test]
    fn note_inputs_keep_the_ordered_references_and_whole_cell_measure() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/axis.rs",
                &[
                    ("checked_rem(cell.units)?", "checked_div(cell.units)?"),
                    (
                        "if !cell.is_positive() || cell > self {",
                        "if !cell.is_positive() || cell >= self {",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                &[
                    (
                        "self.line_extent.whole_cells(cell)",
                        "cell.whole_cells(cell)",
                    ),
                    (
                        "parallel_area(self) -> Option<ParallelNoteArea> {\n        self.parallel",
                        "parallel_area(self) -> Option<ParallelNoteArea> {\n        None",
                    ),
                    (
                        "pub const fn line_extent(self) -> InlineExtent {\n        self.line_extent",
                        "pub const fn line_extent(self) -> InlineExtent {\n        InlineExtent::zero()",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/region/grid/parallel/area.rs",
                &[
                    (
                        "cell(self) -> i32 {\n        self.cell",
                        "cell(self) -> i32 {\n        1",
                    ),
                    (
                        "line_extent(self) -> InlineExtent {\n        self.line_extent",
                        "line_extent(self) -> InlineExtent {\n        InlineExtent::zero()",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "for item in document_items(document, \"notes\", \"invalid notes\")? {",
                        "for item in document_items(document, \"notes\", \"invalid notes\")?.iter().rev() {",
                    ),
                    (
                        ".filter(|_| side == (mode == \"vertical-rl\"))",
                        ".filter(|_| side != (mode == \"vertical-rl\"))",
                    ),
                    (
                        "parallel_measure(area, cell).ok_or",
                        "parallel_measure(area, grid.metrics.line_extent).ok_or",
                    ),
                    (
                        "margin_measure(grid.metrics.line_extent, cell)",
                        "margin_measure(cell, grid.metrics.line_extent)",
                    ),
                    (
                        "let byte = offset(anchor.get(\"offset\"), \"anchor offset\")?;",
                        "let byte = 0;",
                    ),
                    (
                        "non_empty_string(measured.get(\"source\"), \"footnote source\")?;",
                        "string(measured.get(\"source\"), \"footnote source\")?;",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn the_layout_uses_the_illustration_weight_and_clearance() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/illustration.rs",
                &[
                    (
                        "inside: 2,\n            outside: 1,",
                        "inside: 1,\n            outside: 2,",
                    ),
                    (
                        "if inside <= 0_i32 || outside <= 0_i32",
                        "if inside < 0_i32 || outside <= 0_i32",
                    ),
                    ("self.inside = inside;", "self.inside = outside;"),
                ],
            ),
            (
                "crates/jlreq-core/src/region/page_plan/wrapping.rs",
                &[
                    (
                        "if gap.is_negative() || least <= 0_i32",
                        "if gap.is_negative() || least < 0_i32",
                    ),
                    (
                        "self.clearance = Some((gap, least));",
                        "self.clearance = Some((gap, 1));",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                &[(
                    "pub const fn em(self) -> i32 {\n        self.em",
                    "pub const fn em(self) -> i32 {\n        1",
                )],
            ),
        ]);
    }

    #[test]
    fn the_sample_engine_reads_attachments_and_builds_the_requested_tables() {
        let root = workspace_root().expect("workspace");
        let tree = Tree::load(&root).expect("sources");
        let pages = "crates/jlreq-conformance/src/footnotes.rs";
        tree.module_link(pages, "tables")
            .expect("the table adapter");
        wire_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/cursor/table.rs",
                &[
                    ("self.caption = lines;", "self.header = lines;"),
                    ("self.header = rows;", "self.caption = rows;"),
                    ("self.gap = Some(gap);", "self.gap = None;"),
                    ("self.repeat = true;", "self.repeat = false;"),
                    ("self.both = true;", "self.both = false;"),
                ],
            ),
            (
                "crates/jlreq-conformance/src/footnotes/tables.rs",
                &[
                    ("mark: &input.mark,", "mark: &other.mark,"),
                    (
                        "header: depths(&input.header),",
                        "header: depths(&input.rows),",
                    ),
                    (
                        ".with_caption(&input.caption);",
                        ".with_caption(&input.header);",
                    ),
                    (
                        "input.repeat_header == Some(crate::protocol::RepeatHeader::Every)",
                        "input.repeat_header == Some(crate::protocol::RepeatHeader::Page)",
                    ),
                    (
                        "input.split_rule == Some(crate::protocol::SplitRule::Both)",
                        "input.split_rule == Some(crate::protocol::SplitRule::Continuation)",
                    ),
                    ("if input.every {", "if input.both {"),
                    ("if input.both {", "if !input.both {"),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        ".map_or(Ok(9), |n| positive_i32(Some(n), \"minimum_cells\"))?;",
                        ".map_or(Ok(8), |n| positive_i32(Some(n), \"minimum_cells\"))?;",
                    ),
                    ("if rows.is_empty() {", "if !rows.is_empty() {"),
                    (
                        "caption: heights(\"caption\")?,",
                        "caption: heights(\"header\")?,",
                    ),
                    (
                        "let [inside, outside] = array(ratio, \"illustration weight\")?",
                        "let [outside, inside] = array(ratio, \"illustration weight\")?",
                    ),
                    (
                        "for picture in document_items(document, \"illustrations\", \"invalid illustrations\")? {",
                        "for picture in document_items(document, \"tables\", \"invalid illustrations\")? {",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn reference_checks_keep_the_identifier_scope_and_exact_cluster_starts() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "type EndnoteInput<'a> = ((&'a str, usize),",
                    "type EndnoteInput<'a> = ((&'a str, u16),",
                ),
                (
                    "pub(crate) byte: usize,\n    pub(crate) paragraph: Value,",
                    "pub(crate) byte: u32,\n    pub(crate) paragraph: Value,",
                ),
                (
                    "pub(crate) endnote: Option<EndnoteInput<'a>>,",
                    "pub(crate) endnote: EndnoteInput<'a>,",
                ),
                (
                    "pub(crate) blocks: Vec<DocumentBlock<'a>>,",
                    "pub(crate) blocks: std::collections::VecDeque<DocumentBlock<'a>>,",
                ),
                (
                    "!ids.insert(table.mark.id)",
                    "!ids.insert(table.mark.target)",
                ),
                ("!marks.contains(&mark)", "marks.contains(&mark)"),
                (
                    "if block.heading.is_some() {\n            continue;",
                    "if block.heading.is_none() {\n            continue;",
                ),
                (
                    "marks.insert((block.id, first));",
                    "marks.insert((block.id, 0));",
                ),
                (
                    "!marks.contains(&(figure.target, figure.byte))",
                    "!marks.contains(&(figure.target, 0))",
                ),
                (
                    "!marks.contains(&(table.mark.target, table.mark.byte))",
                    "!marks.contains(&(table.mark.id, table.mark.byte))",
                ),
                (
                    "!marks.contains(&(note.target, note.byte))",
                    "!marks.contains(&(note.id, note.byte))",
                ),
                ("} else if note.side {", "} else if !note.side {"),
                (
                    "input.grid.is_none() && input.blocks.iter().any(|block| block.heading.is_some())",
                    "input.grid.is_some() && input.blocks.iter().any(|block| block.heading.is_some())",
                ),
            ],
        )]);
    }

    #[test]
    fn document_validation_precedes_both_layout_paths_and_keeps_the_grid() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/sample_engine.rs",
            &[
                (
                    "    check_paragraphs(&input)?;",
                    "    let _ = check_paragraphs(&input);",
                ),
                (
                    "input.grid.zip(input.labels.take())",
                    "input.grid.zip(input.labels.take().filter(|_| false))",
                ),
                (
                    "|_| result.get(\"spreads\").is_some()",
                    "|_| result.get(\"spreads\").is_none()",
                ),
                (
                    "let (width, height) = page.dimensions(mode);",
                    "let (height, width) = page.dimensions(mode);",
                ),
                (
                    "|_| !input.blocks.is_empty()",
                    "|_| input.blocks.is_empty()",
                ),
                (
                    "return footnotes::paginate(&input, geometry);",
                    "return footnotes::paginate(&input, &Value::Null);",
                ),
                (
                    "text_response(input, grid.as_ref())",
                    "text_response(input, None)",
                ),
            ],
        )]);
    }

    #[test]
    fn continuous_layout_keeps_each_block_and_discards_earlier_rows_on_refusal() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/sample_engine.rs",
            &[
                (
                    "for block in input.blocks {",
                    "for block in input.blocks.into_iter().rev() {",
                ),
                (
                    "\"code\":code, \"range\":[range.start,range.end]",
                    "\"code\":code, \"range\":[range.start,0]",
                ),
                (
                    ".map(|line| json!({\"block_id\": id, \"line\": line}))",
                    ".map(|line| json!({\"block_id\": \"\", \"line\": line}))",
                ),
                (
                    ".map(|note| json!({\"block_id\": id, \"diagnostic\": note}))",
                    ".map(|note| json!({\"block_id\": id, \"line\": note}))",
                ),
                (
                    "let spreads = spreads_json(&[])?;",
                    "let spreads = Vec::<Value>::new();",
                ),
                (
                    "Ok(json!({\"grid\": grid, \"lines\": rows, \"spreads\": spreads, \"diagnostics\": diagnostics}))",
                    "Ok(json!({\"grid\": grid, \"lines\": diagnostics, \"spreads\": spreads, \"diagnostics\": rows}))",
                ),
                (
                    "    Ok(spreads)\n}",
                    "    spreads.push(Value::Null);\n    Ok(spreads)\n}",
                ),
            ],
        )]);
    }

    #[test]
    fn paragraph_output_keeps_every_coordinate_attachment_trim_and_diagnostic() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/sample_engine/protocol.rs",
            &[
                (
                    "layout.lines().iter().map(|line| json!",
                    "layout.lines().iter().rev().map(|line| json!",
                ),
                (
                    "\"inline_origin\": line.inline_origin().units()",
                    "\"inline_origin\": line.block_origin().units()",
                ),
                (
                    "json!({\"cluster\": ordinal})",
                    "json!({\"construct\": ordinal})",
                ),
                (
                    "\"advance\": placement.advance().units()",
                    "\"advance\": placement.inline().units()",
                ),
                (
                    "attachment.symbol().map(|symbol| symbol.to_string())",
                    "attachment.symbol().map(|symbol| format!(\"{symbol}{symbol}\"))",
                ),
                (
                    "jlreq_core::TrimSide::Before => \"before\"",
                    "jlreq_core::TrimSide::Before => \"after\"",
                ),
                (
                    "jlreq_core::Severity::Error => \"error\"",
                    "jlreq_core::Severity::Error => \"warning\"",
                ),
                (
                    "diagnostic.range().map(|range| [range.start, range.end])",
                    "diagnostic.range().map(|range| [range.end, range.start])",
                ),
                (
                    "WritingMode::VerticalRl => \"vertical-rl\"",
                    "WritingMode::VerticalRl => \"horizontal-tb\"",
                ),
                (
                    "CoordinateTransform::RotateClockwise => \"rotate-clockwise\"",
                    "CoordinateTransform::RotateClockwise => \"identity\"",
                ),
                (
                    "\"inline\": size.inline().units(), \"block\": size.block().units()",
                    "\"inline\": size.block().units(), \"block\": size.inline().units()",
                ),
            ],
        )]);
    }

    #[test]
    fn pagination_checks_the_first_oversize_illustration_before_paragraph_refusals() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/footnotes.rs",
            &[
                (
                    "figures.iter().find_map(|(anchor, item, _)|",
                    "figures.iter().rev().find_map(|(anchor, item, _)|",
                ),
                (
                    "item.position(grid, grid.size().block())",
                    "item.position(grid, BlockExtent::zero())",
                ),
                (
                    ".is_none()\n            .then_some(anchor.id)",
                    ".is_some()\n            .then_some(anchor.id)",
                ),
                (".then_some(anchor.id)", ".then_some(anchor.target)"),
                (
                    "    if let Some(id) = first_oversize_illustration(grid, figures) {\n        return Ok(refusal(id, \"layout.illustration-does-not-fit\", 0..0));\n    }",
                    "",
                ),
                (
                    "return Ok(refusal(id, \"layout.illustration-does-not-fit\", 0..0));",
                    "return Ok(refusal(id, \"layout.illustration-does-not-fit\", 0..1));",
                ),
                (
                    "json!({\"refusal\":{\"block_id\":id,\"code\":code,\"range\":[range.start,range.end]}})",
                    "json!({\"refusal\":{\"block_id\":code,\"code\":id,\"range\":[range.start,range.end]}})",
                ),
            ],
        )]);
    }

    #[test]
    fn line_passes_partition_even_when_the_widow_pass_replaces_the_path() {
        requires_theorem(super::Projection::Wire, "Jlreq.Wire.line_passes_partition");
    }

    #[test]
    fn line_search_retains_an_attainable_rank_at_both_cost_ceilings() {
        requires_theorem(super::Projection::Wire, "Jlreq.Wire.line_search_attained");
    }

    #[test]
    fn line_search_requires_a_minimum_over_all_admissible_arrangements() {
        requires_theorem(super::Projection::Wire, "Jlreq.Wire.line_search_minimum");
    }

    #[test]
    fn line_search_cannot_exclude_competing_paths_or_truncate_their_costs() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire/LineSearch.lean",
            &[
                (
                    "b ∈ keys → lineOpen .spec mandatory a b",
                    "b ∈ mandatory → lineOpen .spec mandatory a b",
                ),
                (
                    "prior.1 + (price a b).1",
                    "lineSum .spec prior.1 (price a b).1",
                ),
            ],
        )]);
    }

    #[test]
    fn line_search_keeps_the_first_node_required_intervals_and_previous_costs() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/composition.rs",
                &[
                    (
                        "self.search(ParagraphInput { paragraph, style }, trace, Widow::Allow)",
                        "self.search(ParagraphInput { paragraph, style }, trace, paragraph.widow)",
                    ),
                    (
                        "if natural_clusters >= usize::from(minimum)",
                        "if natural_clusters > usize::from(minimum)",
                    ),
                    (
                        "for end in 1..self.candidates.len()",
                        "for end in 2..self.candidates.len()",
                    ),
                    (".nodes.first_mut() else {", ".nodes.last_mut() else {"),
                    ("(mandatory_partition_start..end).rev()", "(0..end).rev()"),
                    (
                        "mandatory_partition_start = end;",
                        "mandatory_partition_start = 0;",
                    ),
                    (
                        "if start.cost == UNREACHED {",
                        "if start.cost != UNREACHED {",
                    ),
                    (
                        "cost_sum(start.cost, charges.edge_cost)",
                        "cost_sum(NOTHING, charges.edge_cost)",
                    ),
                    (
                        "search_candidate_precedes(total_cost, edge.start, *current)",
                        "search_candidate_precedes(total_cost, edge.end, *current)",
                    ),
                    ("previous: edge.start,", "previous: edge.end,"),
                ],
            ),
            (
                "crates/jlreq-core/src/pipeline/cost.rs",
                &[
                    (
                        "component_sum(first.rest, second.rest)",
                        "component_sum(first.overrun, second.rest)",
                    ),
                    ("4_611_686_018_427_387_903;", "4_611_686_018_427_387_902;"),
                ],
            ),
            (
                "crates/jlreq-core/src/pipeline/search.rs",
                &[(
                    "(cost, start) < (current.cost, current.previous)",
                    "(cost, start) > (current.cost, current.previous)",
                )],
            ),
            (
                "crates/jlreq-core/src/arith.rs",
                &[(
                    "first.saturating_add(second).min(ceiling)",
                    "first.saturating_add(second).max(ceiling)",
                )],
            ),
        ]);
    }

    #[test]
    fn a_candidate_line_is_reduced_within_its_own_context() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let found = super::search::check_line_search(&tree).map_err(|error| error.to_string());
        assert_eq!(found, Ok(()));
        let file = "crates/jlreq-core/src/pipeline/composition.rs";
        let original = tree.text(file).expect("composer").to_owned();
        let call = "reduced_line_width(\n                context.with_style(paragraph, style),";
        assert_eq!(original.matches(call).count(), 1);
        for context in ["LineContext { index: 0, ..context }", "pass.context"] {
            let other = original.replace(call, &call.replace("context", context));
            tree.texts.insert(file.to_owned(), other);
            assert!(super::search::check_line_search(&tree).is_err());
        }
    }

    #[test]
    fn page_positions_use_the_ordered_candidates_of_the_original_paragraph() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/composition.rs",
                &[
                    ("offset: opportunity.offset(),", "offset: 0,"),
                    (
                        "!is_internal_furiwake_offset(paragraph, opportunity.offset())",
                        "is_internal_furiwake_offset(paragraph, opportunity.offset())",
                    ),
                    (
                        "self.candidates.push(Candidate {\n            offset: 0,",
                        "self.candidates.push(Candidate {\n            offset: 1,",
                    ),
                    (
                        ".map(|candidate| cluster_index_at_or_after(paragraph, candidate.offset))",
                        ".map(|candidate| cluster_index_at_or_after(paragraph, 0))",
                    ),
                    (
                        ".get(edge.start)\n                .ok_or_else(missing_origin)?\n                .offset",
                        ".get(edge.end)\n                .ok_or_else(missing_origin)?\n                .offset",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/pipeline/composition/pagination.rs",
                &[
                    (
                        "let offset = item.candidates.get(start)?.offset;",
                        "let offset = item.candidates.get(block)?.offset;",
                    ),
                    (
                        "let line = self.candidate_line(CandidateEdge { start, end }, state.lines)?;",
                        "let line = self.candidate_line(CandidateEdge { start: end, end }, state.lines)?;",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/LineAddresses.lean",
                &[
                    ("0 :: (stated.filter", "1 :: (stated.filter"),
                    ("if stop = 0 then [0]", "if stop = 1 then [0]"),
                    (
                        "(items.map Prod.fst) ++ [stop]",
                        "(items.map Prod.snd) ++ [stop]",
                    ),
                    (
                        "(points paragraph)[index]?.getD 0",
                        "(points paragraph)[0]?.getD 0",
                    ),
                    ("visits.map (lineAddress points)", "visits.reverse"),
                    (
                        "(lineByte points paragraph attempt.start)",
                        "(lineByte points paragraph attempt.finish)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn every_repeat_charges_the_shared_budget_and_refuses_a_failed_repair() {
        wire_rejects(&[(
            "crates/jlreq-core/src/pipeline/composition/joint.rs",
            &[
                ("return Ok(CheckedJointPass { pass });", "continue;"),
                ("core::iter::once(first).chain(rest)", "rest.iter()"),
                (
                    "const REPAIR_TRANSITION: usize = 1;",
                    "const REPAIR_TRANSITION: usize = 0;",
                ),
                (
                    "composer.charge_transitions(REPAIR_TRANSITION)?;",
                    "composer.charge_transitions(0)?;",
                ),
                (
                    "composer.charge_transitions(REPAIR_TRANSITION)?;",
                    "let _ = composer.charge_transitions(REPAIR_TRANSITION);",
                ),
                (
                    "add_pressure(state, repair)?;",
                    "let _ = add_pressure(state, repair);",
                ),
            ],
        )]);
    }

    #[test]
    fn search_charges_include_forbidden_starts_and_tabbed_spans_on_both_passes() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/composition.rs",
                &[
                    (
                        "self.transitions,\n            amount,\n            self.limits.max_search_transitions()",
                        "0,\n            amount,\n            self.limits.max_search_transitions()",
                    ),
                    (
                        ".and_then(|span| span.checked_add(1))",
                        ".and_then(|span| span.checked_add(0))",
                    ),
                    (
                        ".get(start_ordinal..end_ordinal)\n            .is_some_and(|signs| signs.iter().any(|sign| *sign))",
                        ".get(start_ordinal..end_ordinal)\n            .is_some_and(|signs| signs.iter().all(|sign| *sign))",
                    ),
                    ("if pass.prunes {", "if !pass.prunes {"),
                    (
                        "self.charge_transitions(1)?;\n        let start = *self.nodes.get(edge.start)",
                        "self.charge_transitions(0)?;\n        let start = *self.nodes.get(edge.start)",
                    ),
                    (
                        "self.prepared.regular = paragraph.constructs.is_empty()",
                        "self.prepared.regular = true",
                    ),
                    (
                        ".checked_add(pass.input.paragraph.constructs.len())",
                        ".checked_add(1)",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/limits.rs",
                &[("if next > limit {", "if next >= limit {")],
            ),
            (
                "proofs/lean/Jlreq/Wire/SearchWork.lean",
                &[
                    (
                        "if next > capacity then none",
                        "if next ≥ capacity then none",
                    ),
                    ("if next > limit then none", "if next ≥ limit then none"),
                    ("| none => [1]", "| none => []"),
                    ("[distance + constructs]", "[distance]"),
                    (
                        "if tab then [distance + 1] else []",
                        "if tab then [distance] else []",
                    ),
                    (
                        "let tabs := if step.tab then state.active else state.tabs",
                        "let tabs := state.tabs",
                    ),
                    (
                        "let lengths := state.lengths + step.width * state.active",
                        "let lengths := state.lengths + step.width",
                    ),
                    (
                        "let extra := tabs * (finish + 1) - tabOrigins",
                        "let extra := tabs * finish - tabOrigins",
                    ),
                    (
                        "if step.forced then freshWork used",
                        "if step.forced then freshWork 0",
                    ),
                    (
                        "if retry then cost + cost else cost",
                        "if retry then cost else cost",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn paragraph_refusals_cross_the_line_note_and_document_calls_without_ending_the_stream() {
        wire_rejects(&[
            (
                "proofs/lean/Jlreq/Wire/Continuous.lean",
                &[
                    (
                        "abbrev RowComposer := JsonDatum →",
                        "abbrev RowComposer := Bool →",
                    ),
                    (
                        "abbrev ContinuousResult := (String ×",
                        "abbrev ContinuousResult := (Nat ×",
                    ),
                    ("| fatal (message : String)", "| fatal (message : Nat)"),
                    (
                        "def transitionCode : String := \"compose.transition-limit\"",
                        "def transitionCode : String := \"compose.tab-stop-limit\"",
                    ),
                    (
                        "(String.ofList (inputChars input)).utf8ByteSize",
                        "(String.ofList (inputChars input)).length",
                    ),
                    (".exhausted (transitionEnd block.text)", ".exhausted 0"),
                    ("rangeReply (0,size)", "rangeReply (size,size)"),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/LayoutRows.lean",
                &[
                    (
                        "abbrev ParagraphEngine := JsonDatum →",
                        "abbrev ParagraphEngine := Bool →",
                    ),
                    ("rangeReply (0,transitionEnd value)", "rangeReply (0,0)"),
                    (
                        "| .error (.fatal message) => .inl message",
                        "| .error (.fatal message) => .inr message",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/LineSearch.lean",
                &[
                    (
                        "abbrev LinePreparation := JsonDatum →",
                        "abbrev LinePreparation := Bool →",
                    ),
                    (
                        "(place input path warning).mapError ParagraphIssue.fatal",
                        "(place input path warning).mapError (fun _ => .exhausted)",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/ParagraphLimits.lean",
                &[(
                    ".inl (block.id,transitionCode,0,sourceEnd reader block.text)",
                    ".inl (block.id,transitionCode,0,0)",
                )],
            ),
            (
                "proofs/lean/Jlreq/Wire/NoteAdmission.lean",
                &[(
                    ".inl (job.1.block.id,transitionCode,0,sourceEnd reader job.1.block.text)",
                    ".inl (job.1.target,transitionCode,0,sourceEnd reader job.1.block.text)",
                )],
            ),
        ]);
    }

    #[test]
    fn actual_search_charges_reach_the_output_and_leave_the_rest_of_the_stream_readable() {
        wire_rejects(&[
            (
                "proofs/lean/Jlreq/Wire/SearchWork.lean",
                &[
                    ("  clusterEnd : Nat → Bool", "  clusterEnd : Bool → Nat"),
                    ("  tabEnd : Nat → Bool", "  tabEnd : Nat → Nat"),
                    ("  declared : Nat → Bool", "  declared : Nat → Option Bool"),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/LineSearch.lean",
                &[
                    ("  minimum : Option Nat", "  minimum : Option Bool"),
                    ("  price : Bool → EdgePrice", "  price : Nat → EdgePrice"),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    ("  replies : List (List UInt8)", "  replies : List UInt8"),
                    ("  messages : Nat", "  messages : Int"),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/SearchRefusal.lean",
                &[
                    (
                        "chargedLines reader limit problem work",
                        "chargedLines reader limit problem exampleMeter",
                    ),
                    (
                        "| none => .error .exhausted",
                        "| none => .error (.fatal transitionCode)",
                    ),
                    ("s.messages - 1", "s.messages"),
                    ("s.stream - 1", "s.stream"),
                    ("s.number + 1", "s.number"),
                    (
                        "output.toUTF8.data.toList ++ [10]",
                        "output.toUTF8.data.toList",
                    ),
                    ("s.replies.reverse ++ [", "[] ++ ["),
                ],
            ),
        ]);
    }

    #[test]
    fn regular_search_preserves_the_first_strictly_worse_inspection_and_its_lower_bound() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/search.rs",
                &[
                    ("last) = end.checked_sub(1)", "last) = end.checked_sub(0)"),
                    (
                        "range_sum(&prepared.minimum_prefix, start, last)",
                        "range_sum(&prepared.minimum_prefix, start, end)",
                    ),
                    (
                        "let start = prefix.get(start).copied().unwrap_or(0);",
                        "let start = prefix.get(0).copied().unwrap_or(0);",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/pipeline/composition.rs",
                &[
                    ("i64::from(cluster_own_advance(paragraph, ordinal))", "0"),
                    (
                        "clamped_wide_sum(previous_minimum, minimum)",
                        "clamped_wide_sum(0, minimum)",
                    ),
                    (
                        "fast_minimum_width(&self.prepared, start_ordinal, end_ordinal)",
                        "fast_minimum_width(&self.prepared, 0, end_ordinal)",
                    ),
                    (
                        "mandatory_partition_start = end;",
                        "mandatory_partition_start = 0;",
                    ),
                    ("start.cost == UNREACHED", "start.cost != UNREACHED"),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/SearchPruning.lean",
                &[
                    (
                        "if Search.stop low available next.1 then",
                        "if Search.stop low available next.2.1 then",
                    ),
                    ("(some next,1)", "(some next,0)"),
                    ("| none :: rest => 1 +", "| none :: rest => 0 +"),
                    (
                        "min (low - available) lineCeiling",
                        "min (available - low) lineCeiling",
                    ),
                    (
                        "prefixAt (endPos - 1) - prefixAt startPos",
                        "prefixAt endPos - prefixAt startPos",
                    ),
                ],
            ),
        ]);
    }

    const REGULAR_WORK_MUTATIONS: &[(&str, &str)] = &[
        (
            "if suppressed then 0 else advance - trim",
            "if suppressed then 0 else advance",
        ),
        (
            "if regularBarrier problem k then [item] else item :: slots",
            "if regularBarrier problem k then [] else item :: slots",
        ),
        (
            "if input.declared k then none :: slots else slots",
            "if input.declared k then slots else none :: slots",
        ),
        (
            "let decision := pruneScan input.available none rows",
            "let decision := pruneScan 0 none rows",
        ),
        (
            "(item.toList ++ rest.1,decision.2 :: rest.2)",
            "(item.toList ++ rest.1,rest.2)",
        ),
        (
            "lineSum .spec entry.2 (cost entry.1 k)",
            "lineSum .spec 0 (cost entry.1 k)",
        ),
        (
            "let result := countRegular input.available none rows",
            "let result := countRegular input.available (some 0) rows",
        ),
        ("if used > limit then none", "if used ≥ limit then none"),
        (
            "if retry then first ++ second else first",
            "if retry then second else first",
        ),
        (
            "if retry then pass true else some natural",
            "if retry then pass false else some natural",
        ),
        (
            "let best := if kept = 0 then 0 else min kept cost",
            "let best := if kept = 0 then 0 else max kept cost",
        ),
        ("List.replicate amount 1", "List.replicate amount 0"),
        (
            "regularBreaks reader searchLimit plan",
            "regularBreaks reader 0 plan",
        ),
        ("(rawPlan plan)", "(rawPlan priceExample)"),
    ];

    #[test]
    fn regular_passes_keep_the_normalized_prefix_forbidden_slots_and_first_cost() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/adjustment.rs",
                &[
                    ("frame_trim(paragraph, ordinal).total(),", "0,"),
                    (
                        "clamped_metric_sum(self.before, self.after)",
                        "clamped_metric_sum(self.before, self.before)",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/arith.rs",
                &[
                    (
                        "clamped_wide_sum(left: i64, right: i64) -> i64 {\n    left.saturating_add(right)",
                        "clamped_wide_sum(left: i64, right: i64) -> i64 {\n    left.wrapping_add(right)",
                    ),
                    (
                        "clamped_metric_difference(left: i32, right: i32) -> i32 {\n    left.saturating_sub(right)",
                        "clamped_metric_difference(left: i32, right: i32) -> i32 {\n    left.saturating_add(right)",
                    ),
                    (
                        "fn clamped_metric_sum(left: i32, right: i32) -> i32 {\n    left.saturating_add(right)",
                        "fn clamped_metric_sum(left: i32, right: i32) -> i32 {\n    left.saturating_sub(right)",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/pipeline/composition.rs",
                &[
                    (
                        "for start in (mandatory_partition_start..end).rev() {",
                        "for start in (0..end).rev() {",
                    ),
                    (
                        "self.charge_transitions(1)?;\n        let start = *self.nodes.get(edge.start)",
                        "let start = *self.nodes.get(edge.start)",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/RegularWork.lean",
                REGULAR_WORK_MUTATIONS,
            ),
        ]);
    }

    const LINE_PRICE_CHANGES: &[(&str, &[(&str, &str)])] = &[
        (
            "crates/jlreq-core/src/pipeline/cost.rs",
            &[
                ("HALF_UP_FACTOR: u64 = 2;", "HALF_UP_FACTOR: u64 = 1;"),
                (
                    "SHORTFALL_CAP_EMS: u64 = 1_000;",
                    "SHORTFALL_CAP_EMS: u64 = 999;",
                ),
                (
                    "NON_LAST_WEIGHT_EVEN_TEXTURE: u64 = 200;",
                    "NON_LAST_WEIGHT_EVEN_TEXTURE: u64 = 100;",
                ),
                ("LAST_LINE_WEIGHT: u64 = 1;", "LAST_LINE_WEIGHT: u64 = 100;"),
                (
                    "multiply_up_to(shortfall, shortfall, COST_CEILING)",
                    "shortfall",
                ),
                (
                    "parts_per_em * HALF_UP_FACTOR, COST_CEILING),\n        em,",
                    "parts_per_em * HALF_UP_FACTOR, COST_CEILING),\n        0,",
                ),
                (
                    "FORMULA_BEFORE_OPERATOR_CHARGE: u64 = 5_184_000_000;",
                    "FORMULA_BEFORE_OPERATOR_CHARGE: u64 = 10_368_000_000;",
                ),
            ],
        ),
        (
            "crates/jlreq-core/src/arith.rs",
            &[
                (
                    "first.saturating_mul(second).min(ceiling)",
                    "first.wrapping_mul(second).min(ceiling)",
                ),
                (
                    "Err(_) if amount == 0 => 0",
                    "Err(_) if amount == 0 => ceiling",
                ),
                (
                    "const PER_EM: u16 = 720_u16;",
                    "const PER_EM: u16 = 360_u16;",
                ),
            ],
        ),
        (
            "crates/jlreq-core/src/pipeline/composition.rs",
            &[
                (
                    "clamped_wide_difference(measurement.available, measurement.reduced_width)",
                    "clamped_wide_difference(measurement.available, measurement.natural_width)",
                ),
                (
                    "component_sum(discretionary, warichu)",
                    "component_sum(discretionary, 0)",
                ),
                (
                    "component_sum(formula, widow)",
                    "component_sum(formula, formula)",
                ),
                ("rest: component_sum(badness, charges)", "rest: charges"),
            ],
        ),
        (
            "proofs/lean/Jlreq/Wire/EdgeCosts.lean",
            &[
                (
                    "min (a * b) 18446744073709551615",
                    "min (a + b) 18446744073709551615",
                ),
                (
                    "if rate = 0 then 0 else lineCeiling",
                    "if rate = 0 then lineCeiling else 0",
                ),
                (
                    "min (available - width).toNat (1000 * em)",
                    "min (available - width).toNat (100 * em)",
                ),
                (
                    "lineProduct .rust miss (720 * 2)",
                    "lineProduct .rust miss 720",
                ),
                (
                    "if last then 1 else if even then 200 else 100",
                    "if last then 1 else if even then 100 else 200",
                ),
                (
                    "lineProduct .rust square weight",
                    "lineProduct .rust square 1",
                ),
                ("(width - available).toNat", "(available - width).toNat"),
                (
                    "lineSum .rust formula widow",
                    "lineSum .rust formula formula",
                ),
                (
                    "min (bad + disc + war + formula + widow) lineCeiling",
                    "min (bad + disc + war + formula) lineCeiling",
                ),
                (
                    "lineSum .racket (lineSum .racket bad charged) widow",
                    "lineSum .racket bad charged",
                ),
                (
                    "componentParts reader available width em",
                    "componentParts reader available none em",
                ),
                (
                    "feeTotal reader bad disc war formula widow",
                    "feeTotal reader bad disc war formula 0",
                ),
            ],
        ),
    ];

    #[test]
    fn line_prices_keep_rounding_saturation_and_the_charge_at_each_boundary() {
        wire_rejects(LINE_PRICE_CHANGES);
    }

    const DISPLAY_CHANGES: &[(&str, &[(&str, &str)])] = &[
        (
            "crates/jlreq-core/src/pipeline/special.rs",
            &[
                (
                    "let is_independent_formula = boundary.checked_sub(1).is_some_and",
                    "let is_independent_formula = Some(boundary).is_some_and",
                ),
                (
                    "if range.start == 0\n                            && range.end == paragraph.text.source().len()",
                    "if range.end == paragraph.text.source().len()",
                ),
                (
                    "&& range.end == paragraph.text.source().len()",
                    "&& range.end >= offset",
                ),
                (
                    "&& range.start < offset\n                            && offset < range.end",
                    "&& range.start <= offset\n                            && offset <= range.end",
                ),
                (
                    "if !is_independent_formula {",
                    "if is_independent_formula {",
                ),
                (
                    ".get(boundary)\n        .and_then(|cluster| single_cluster_character(paragraph, cluster))",
                    ".get(0)\n        .and_then(|cluster| single_cluster_character(paragraph, cluster))",
                ),
                (
                    "if after.is_some_and(is_math_symbol) {",
                    "if after.is_some_and(is_math_operator) {",
                ),
                (
                    "} else if after.is_some_and(is_math_operator) {",
                    "} else if after.is_some_and(is_math_symbol) {",
                ),
                (
                    "        FORMULA_BEFORE_OTHER_CHARGE\n    }\n}",
                    "        FORMULA_BEFORE_OPERATOR_CHARGE\n    }\n}",
                ),
                (
                    "characters.next().is_none().then_some(character)",
                    "Some(character)",
                ),
            ],
        ),
        (
            "proofs/lean/Jlreq/Wire/DisplayFormula.lean",
            &[
                (
                    "17 ∈ classNumbers rows key → 18 ∉ classNumbers rows key",
                    "17 ∈ classNumbers rows key → 20 ∉ classNumbers rows key",
                ),
                (
                    "if scalarListed rows width ideograph c 17 then some 17",
                    "if scalarListed rows width ideograph c 17 then some 18",
                ),
                (
                    "if scalarListed rows width ideograph c 18 then some 18",
                    "if scalarListed rows width ideograph c 18 then none",
                ),
                (
                    "| .ocaml => (ocamlSingle piece).bind",
                    "| .ocaml => piece.head?.bind",
                ),
                (
                    "| .haskell => selectedMathClass rows width piece",
                    "| .haskell => selectedMathClass rows width (piece.take 1)",
                ),
                ("if piece.length == 1 then", "if piece.length > 0 then"),
                (
                    "(racketListings rows ideograph key).find? formulaClass",
                    "(racketListings rows ideograph key).head?",
                ),
                ("ranges.contains (0,stop)", "ranges.contains (0,offset)"),
                ("0 < offset ∧ offset < stop", "0 ≤ offset ∧ offset < stop"),
                (
                    "range.1 == 0 && range.2 == stop",
                    "range.1 == 0 || range.2 == stop",
                ),
                ("| some 17 => 0", "| some 17 => 5184000000"),
                ("| some 18 => 5184000000", "| some 18 => 10368000000"),
                ("| _ => 10368000000", "| _ => 0"),
                (
                    "then tokenFee (followingClass reader rows width ideograph piece)",
                    "then tokenFee none",
                ),
            ],
        ),
    ];

    #[test]
    fn display_costs_keep_the_whole_formula_and_the_class_after_the_break() {
        wire_rejects(DISPLAY_CHANGES);
    }

    #[test]
    fn failed_tables_are_ordered_by_line_start_anchor_and_registration() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/tables.rs",
                &[
                    (
                        ".partition_point(|t| t.mark <= mark)",
                        ".partition_point(|t| t.mark < mark)",
                    ),
                    (
                        "let start = self.tables.partition_point(|t| t.mark < range.start);",
                        "let start = self.tables.partition_point(|t| t.mark <= range.start);",
                    ),
                    (
                        ".take_while(|t| t.mark < range.end)",
                        ".take_while(|t| t.mark <= range.end)",
                    ),
                    (
                        ".ok_or((table.mark.1, table.id))?",
                        ".ok_or((table.id, table.mark.1))?",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/pipeline/composition/pagination.rs",
                &[
                    (
                        "work.failed_table.max(Some((line.source_start, byte, id)))",
                        "work.failed_table.max(Some((byte, line.source_start, id)))",
                    ),
                    (
                        "(origin == start).then_some(id)",
                        "(origin <= start).then_some(id)",
                    ),
                    (
                        "Self::failed_table(item.failed_table, offset)",
                        "Self::failed_table(item.failed_table, start)",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/TableFailure.lean",
                &[
                    ("entry.1.mark.byte < finish", "entry.1.mark.byte ≤ finish"),
                    ("start ≤ entry.1.mark.byte", "start < entry.1.mark.byte"),
                    ("Search.laterTable a b", "Search.laterTable b b"),
                    ("entry.1.mark.id == id", "entry.1.mark.id != id"),
                    ("List.find? failed group.reverse", "List.find? failed group"),
                    (".idxOf registration", ".idxOf 0"),
                ],
            ),
        ]);
    }

    #[test]
    fn the_first_unpaired_heading_blocks_only_reachable_transitions() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/inline_heading.rs",
                &[
                    (
                        ".keys().copied().find(|&index| {",
                        ".keys().rev().copied().find(|&index| {",
                    ),
                    (
                        "let body = index.checked_add(1).and_then",
                        "let body = index.checked_add(2).and_then",
                    ),
                    (
                        "|| self.endnotes.contains_key(&next)",
                        "|| self.endnotes.contains_key(&index)",
                    ),
                    (
                        "body.is_none() || source(index) != body",
                        "body.is_none() && source(index) != body",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/pipeline/composition/pagination.rs",
                &[
                    (
                        "(!p.text.clusters().is_empty()).then_some(p.writing_mode)",
                        "Some(p.writing_mode)",
                    ),
                    (
                        ".filter(|_| unpaired != Some(index))",
                        ".filter(|_| unpaired != Some(start))",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/HeadingPair.lean",
                &[
                    (
                        "if vacantNote .racket block.text then none",
                        "if vacantNote .racket block.text then some true",
                    ),
                    ("| .shared .. => true", "| .shared .. => false"),
                    (
                        "pageBlockAt reader blocks (index + 1)",
                        "pageBlockAt reader blocks index",
                    ),
                    (
                        "body.isNone || source != body",
                        "body.isNone && source != body",
                    ),
                    (
                        "(List.range blocks.length).filter (sharedIndex blocks)",
                        "(List.range blocks.length).reverse.filter (sharedIndex blocks)",
                    ),
                    (
                        "firstUnpaired blocks == some index",
                        "firstUnpaired blocks != some index",
                    ),
                    (
                        "pairPrefix reader blocks n && !pairBarrier reader blocks n",
                        "pairPrefix reader blocks n || !pairBarrier reader blocks n",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn a_blocked_page_keeps_the_furthest_source_and_the_original_failure_range() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                &[
                    (
                        "Err(error) => return page_failure(input, &composer, &error)",
                        "Err(error) => return page_failure(input, &jlreq_core::Composer::new(), &error)",
                    ),
                    (
                        "let block = input.blocks.get(index).ok_or(\"missing paragraph\")?;",
                        "let block = input.blocks.first().ok_or(\"missing paragraph\")?;",
                    ),
                    (
                        "if block.heading.is_some() && *error == jlreq_core::PageError::NoPlacement",
                        "if block.heading.is_none() && *error == jlreq_core::PageError::NoPlacement",
                    ),
                    (
                        "        0..text.len(),\n    ))",
                        "        1..text.len(),\n    ))",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/pipeline/composition/pagination.rs",
                &[
                    (
                        "unpaired.filter(|&i| i >= paragraphs.len())",
                        "unpaired.filter(|&i| i < paragraphs.len())",
                    ),
                    (
                        "let mut path = self.page_search(&mut work, unpaired)?",
                        "let mut path = self.page_search(&mut work, None)?",
                    ),
                    (
                        "let bought = self.page_search(&mut work, unpaired)?",
                        "let bought = self.page_search(&mut work, None)?",
                    ),
                    (
                        ".filter(|_| unpaired != Some(index))",
                        ".filter(|_| unpaired == Some(index))",
                    ),
                    (
                        "let last = graph.last_key_value();",
                        "let last = graph.first_key_value();",
                    ),
                    (
                        "self.unplaced = last.map(|(&(index, _), _)| index);",
                        "self.unplaced = last.map(|(&(index, _), _)| 0);",
                    ),
                    (
                        "Self::failed_table(item.failed_table, offset)",
                        "Self::failed_table(item.failed_table, 0)",
                    ),
                    (
                        "work.failed_table.max(Some((line.source_start, byte, id)))",
                        "work.failed_table.min(Some((line.source_start, byte, id)))",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn page_refusals_preserve_the_position_role_and_table_in_the_checked_definitions() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire/PageFailure.lean",
            &[
                ("(blocks.drop index).head?", "(blocks.drop (index+1)).head?"),
                ("blocks.toArray[index]?", "blocks.toArray[0]?"),
                (
                    "if headingRole reader block.role then headingFailure",
                    "if !headingRole reader block.role then headingFailure",
                ),
                (
                    "(block.id,code,0,sourceEnd reader block.text)",
                    "(block.id,code,1,sourceEnd reader block.text)",
                ),
                (
                    "tableProblem reader table",
                    "tableProblem reader {table with mark := {table.mark with id := block.id}}",
                ),
                (
                    "| .rust => values.foldl max first",
                    "| .rust => values.foldl min first",
                ),
                (
                    ".inr (documentFailure reader id error.1 error.2)",
                    ".inr (documentFailure reader id id error.2)",
                ),
                (
                    "render job groups reports id",
                    "render job groups.reverse reports id",
                ),
                (
                    "(pageAnswer reader search render)",
                    "(pageAnswer .spec search render)",
                ),
                (
                    "visits.filter (fun atKey => atKey.1 == source)",
                    "visits.filter (fun atKey => atKey.1 != source)",
                ),
                ("(blocked.failure point).map", "(blocked.failure (0,0)).map"),
                (
                    "tables[index.val]",
                    "(tables.reverse[index.val]?).getD tables[index.val]",
                ),
                (
                    "(search job)\n    | _,_ => .inl",
                    "(.inr [])\n    | _,_ => .inl",
                ),
            ],
        )]);
    }

    #[test]
    fn the_first_failed_table_retains_its_registration_and_excludes_the_page_search() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                &[
                    (
                        "plan.with_table(index, table.mark.byte, table.into())",
                        "plan.with_table(index, 0, table.into())",
                    ),
                    (
                        "if let Some(registration) = composer.unplaced_table()",
                        "if let Some(registration) = composer.unplaced_paragraph()",
                    ),
                    (
                        ".get(registration)\n            .ok_or(\"missing failed table\")?",
                        ".first()\n            .ok_or(\"missing failed table\")?",
                    ),
                    (
                        "refusal(table.mark.id, \"layout.table-does-not-fit\", 0..0)",
                        "refusal(table.mark.id, \"layout.table-does-not-fit\", 0..1)",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/TableAdmission.lean",
                &[
                    ("if line > room then none", "if line ≥ room then none"),
                    ("reserveLines (room - line) rest", "reserveLines room rest"),
                    ("if row > free then (0,free)", "if row ≥ free then (0,free)"),
                    (
                        "(used + gap - 1) / (em + gap) + 1",
                        "(used + gap - 1) / (em + gap) + 2",
                    ),
                    (
                        "reserveLines room [table.caption,table.header]",
                        "reserveLines room [table.header,table.header]",
                    ),
                    ("(table.rows.take 1).sum", "(table.rows.take 2).sum"),
                    (
                        "decide (table.inline ≤ measure)",
                        "decide (table.inline < measure)",
                    ),
                    ("decide (depth > room)", "decide (depth ≥ room)"),
                    ("slot.2 ≤ key.2", "slot.2 < key.2"),
                    ("(bad.map Prod.snd).min?", "(bad.map Prod.snd).max?"),
                    ("tables.filter rejected", "tables.reverse.filter rejected"),
                    (
                        "\"layout.table-does-not-fit\",0,0",
                        "\"layout.table-does-not-fit\",0,1",
                    ),
                    (
                        "next areas reports route points assets",
                        "next areas reports route points {assets with tables := []}",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn table_admission_checks_the_first_fragment_and_reports_the_first_registration() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/composition/pagination.rs",
                &[
                    (
                        "self.validate_page_plan(paragraphs, plan)?;",
                        "self.validate_page_plan(paragraphs, plan).ok();",
                    ),
                    (
                        "plan.inline_heading(i).is_none() && plan.endnote(i).is_none()",
                        "plan.inline_heading(i).is_none() || plan.endnote(i).is_none()",
                    ),
                    (
                        "plan.check_notes(source)?;",
                        "plan.check_notes(source).ok();",
                    ),
                    (
                        "self.unplaced_table = Some(id);\n            error",
                        "self.unplaced_table = Some(0);\n            error",
                    ),
                    (
                        "pub const fn unplaced_table(&self) -> Option<usize> {\n        self.unplaced_table",
                        "pub const fn unplaced_table(&self) -> Option<usize> {\n        self.unplaced",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/region/page_plan/tables.rs",
                &[
                    ("id: self.tables.len()", "id: 0"),
                    (".min_by_key(|(id, _)| *id)", ".max_by_key(|(id, _)| *id)"),
                    (
                        "if self.heading(block).is_some()",
                        "if self.heading(block).is_none()",
                    ),
                    (
                        "table.rows.iter().any(|&row| row > limit)",
                        "table.rows.iter().any(|&row| row >= limit)",
                    ),
                    (
                        ".fragment(PageCursor::new(self.grid, mode), 0, limit)",
                        ".fragment(PageCursor::new(self.grid, mode), 1, limit)",
                    ),
                ],
            ),
            (
                RESERVATIONS,
                &[
                    (
                        "(mode != WritingMode::HorizontalTb) != note.side",
                        "(mode != WritingMode::HorizontalTb) == note.side",
                    ),
                    (
                        "!note.lines.iter().all(|line| line.fits_column(self.grid))",
                        "!note.lines.iter().any(|line| line.fits_column(self.grid))",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn table_fragment_checks_the_first_row_after_optional_caption_and_header() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/cursor/table.rs",
                &[
                    ("&& self.inline <= limit", "&& self.inline < limit"),
                    (
                        "free = reserve(free, self.caption)?;",
                        "free = reserve(free, self.header)?;",
                    ),
                    (
                        "let header = self.includes_header(start == 0",
                        "let header = self.includes_header(start != 0",
                    ),
                    ("if row > free {", "if row >= free {"),
                    (
                        "(count != 0).then_some((count, free))",
                        "(count == 0).then_some((count, free))",
                    ),
                    ("if self.slot == 0_i32 {", "if self.slot != 0_i32 {"),
                ],
            ),
            (
                "crates/jlreq-core/src/region/grid/cursor.rs",
                &[(
                    "ordinal: 0,\n            slot: 0,",
                    "ordinal: 0,\n            slot: 1,",
                )],
            ),
            (
                "crates/jlreq-core/src/axis.rs",
                &[(
                    "last.checked_div(step)?.checked_add(1)?",
                    "last.checked_div(step)?.checked_add(2)?",
                )],
            ),
        ]);
    }

    #[test]
    fn note_capacity_reserves_the_ceiling_gap_and_selects_the_first_overflow() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                &[
                    (
                        "part.depth > grid.size().block()",
                        "part.depth >= grid.size().block()",
                    ),
                    (
                        "!part.model.fits_column(grid)",
                        "part.model.fits_column(grid)",
                    ),
                    ("if note.note.side {", "if !note.note.side {"),
                    (
                        "\"range\":part.line.get(\"range\")?",
                        "\"range\":part.line.get(\"position\")?",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/NoteOverflow.lean",
                &[
                    ("depth / 2 + depth % 2", "depth / 2"),
                    (
                        "let remaining ← subtractNote available (depthGap .rust depth)",
                        "let remaining ← subtractNote available (depthGap .rust depth + 1)",
                    ),
                    (
                        "if first then subtractNote remaining 2",
                        "if first then subtractNote remaining 1",
                    ),
                    ("decide (cell ≤ measure) &&", "decide (cell < measure) &&"),
                    ("(lines - 1) * (em + gap) + em", "lines * (em + gap) + em"),
                    (
                        "decide (row.1.inset ≥ size.2.2)",
                        "decide (row.1.inset > size.2.2)",
                    ),
                    ("decide (depth > room)", "decide (depth ≥ room)"),
                    (
                        "if side then sideOverflow else footOverflow",
                        "if side then footOverflow else sideOverflow",
                    ),
                    (
                        "(row.1.block.id,code,row.2.range)",
                        "(row.1.target,code,row.2.range)",
                    ),
                    ("match bandFailure with", "match marginFailure with"),
                    (
                        "next areas reports route points assets",
                        "next areas reports.reverse route points assets",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn note_columns_require_a_positive_cell_and_room_for_the_first_separator() {
        wire_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/footnotes.rs",
                &[
                    (
                        "self.cell <= grid.line_extent",
                        "self.cell < grid.line_extent",
                    ),
                    (
                        "self.take(grid.size.block(), true)",
                        "self.take(grid.size.block(), false)",
                    ),
                    (
                        "if !cell.is_positive() || !depth.is_positive()",
                        "if !cell.is_positive() && !depth.is_positive()",
                    ),
                    (
                        "available.checked_sub(self.depth.half_rounded_up())",
                        "available.checked_sub(self.depth)",
                    ),
                    (
                        "remaining.checked_sub(block_extent(2))",
                        "remaining.checked_sub(block_extent(1))",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/axis.rs",
                &[
                    ("self.units < 0\n    }", "self.units <= 0\n    }"),
                    (
                        "Self::from_units(half.saturating_add(remainder))",
                        "Self::from_units(half.saturating_sub(remainder))",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/model.rs",
                &[
                    (
                        "pub const fn block(self) -> BlockExtent {\n        self.block",
                        "pub const fn block(self) -> BlockExtent {\n        BlockExtent::from_units(1)",
                    ),
                    (
                        "!inline.is_positive() || !block.is_positive()",
                        "!inline.is_positive() && !block.is_positive()",
                    ),
                    (
                        "BlockExtent::from_units(size),",
                        "BlockExtent::from_units(1),",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn note_rows_keep_body_order_byte_order_and_ties_in_both_areas() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                &[
                    ("if mark.parallel {", "if !mark.parallel {"),
                    (".get(mark.target)", ".get(mark.id)"),
                    (
                        "self.notes.sort_by_key(|f| (f.anchor, f.note.byte));",
                        "self.notes.sort_unstable_by_key(|f| (f.anchor, f.note.byte));",
                    ),
                    (
                        "self.parallel.sort_by_key(|f| (f.anchor, f.note.byte));",
                        "self.parallel.sort_by_key(|f| (f.note.byte, f.anchor));",
                    ),
                    (
                        "layout.lines().iter().zip(lines.iter_mut())",
                        "layout.lines().iter().rev().zip(lines.iter_mut())",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/NoteOrder.lean",
                &[
                    (
                        "(ids.idxOf row.1.target,row.1.byte)",
                        "(row.1.byte,ids.idxOf row.1.target)",
                    ),
                    (
                        "pair.2.lines.map (fun line => (pair.1,line))",
                        "pair.2.lines.reverse.map (fun line => (pair.1,line))",
                    ),
                    (
                        "notes.reverse.foldl (fun acc pair => chosen pair ++ acc) []",
                        "notes.foldl (fun acc pair => chosen pair ++ acc) []",
                    ),
                    (
                        "notes.foldl (fun acc pair => acc ++ chosen pair) []",
                        "notes.foldl (fun acc pair => chosen pair ++ acc) []",
                    ),
                    (
                        "(chosen pair).foldl (fun kept line => line :: kept) acc",
                        "(chosen pair).foldl (fun kept line => kept ++ [line]) acc",
                    ),
                    ("row.1.byte ≤ other.1.byte", "row.1.byte < other.1.byte"),
                    (
                        "!(decide (other.1.byte < row.1.byte))",
                        "!(decide (other.1.byte ≤ row.1.byte))",
                    ),
                    (
                        "ids.map (fun key => orderedGroup reader key notes)",
                        "ids.reverse.map (fun key => orderedGroup reader key notes)",
                    ),
                    (
                        "(all.filter bandLine).mergeSort",
                        "(all.filter marginLine).mergeSort",
                    ),
                    ("ordered.partition bandLine", "ordered.partition marginLine"),
                    (
                        "groups.map (fun group => group.filter marginLine)",
                        "groups.map (fun group => group.filter bandLine)",
                    ),
                    (
                        "next ordered reports route points assets",
                        "next ordered reports.reverse route points assets",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn note_registration_keeps_the_input_order_and_stops_at_the_first_refusal() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                &[
                    (
                        "for mark in &input.notes {",
                        "for mark in input.notes.iter().rev() {",
                    ),
                    (
                        "let text = &mark.paragraph;",
                        "let text = &input.notes[0].paragraph;",
                    ),
                    ("let id = mark.id;", "let id = mark.target;"),
                    (
                        "if lines.len() != layout.lines().len()",
                        "if lines.len() == layout.lines().len()",
                    ),
                    (
                        ".map(|report| json!({\"block_id\":id,\"diagnostic\":report}))",
                        ".map(|report| json!({\"block_id\":mark.target,\"diagnostic\":report}))",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/NoteAdmission.lean",
                &[
                    ("points.drop blocks.length", "points.take blocks.length"),
                    ("assets.notes.zip", "assets.notes.reverse.zip"),
                    (
                        "paragraphFailure reader job.1.block.text job.2",
                        "paragraphFailure reader job.1.block.text none",
                    ),
                    (".inl (job.1.block.id,issue)", ".inl (job.1.target,issue)"),
                    (
                        "match compose job.1.block.text with",
                        "match compose blankNote with",
                    ),
                    ("(job.1,output) :: prior", "(job.1,output) :: []"),
                    (".ok (.inr prior.reverse)", ".ok (.inr prior)"),
                    (
                        "(paragraphRows reader output).1.length != output.lines.length",
                        "(paragraphRows reader output).1.length == output.lines.length",
                    ),
                    (
                        "storeItems reader placed.1.block.id \"diagnostic\"",
                        "storeItems reader placed.1.target \"diagnostic\"",
                    ),
                    (
                        ".haskell => groups.reverse.flatten",
                        ".haskell => groups.flatten",
                    ),
                    (
                        "(noteReports reader notes)",
                        "(noteReports reader notes.reverse)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn page_preparation_reports_limits_before_heading_size_and_keeps_the_first_block() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                &[
                    (
                        "if source.is_empty() || outside {",
                        "if source.is_empty() && outside {",
                    ),
                    (
                        "if h.measure(grid).is_none()",
                        "if h.measure(grid).is_some()",
                    ),
                    (
                        "return Ok(refusal(block.id, code, 0..source.len()));",
                        "return Ok(refusal(block.id, code, 0..0));",
                    ),
                    (
                        "return Ok(refusal(block.id, code, range)),",
                        "return Ok(refusal(block.id, code, 0..0)),",
                    ),
                    (
                        "return Ok(Some(refusal(id, code, range)));",
                        "return Ok(Some(refusal(id, code, 0..0)));",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire/HeadingAdmission.lean",
                &[
                    ("first ≤ columns - count", "first < columns - count"),
                    (
                        "spanAllowed .rust measure count gap",
                        "spanAllowed .rust measure (count + 1) gap",
                    ),
                    ("first + count ≤ columns", "first + count < columns"),
                    ("count + first ≤ columns", "count + first < columns"),
                    (
                        "!(decide (columns < first + count))",
                        "!(decide (columns ≤ first + count))",
                    ),
                    (".shared .. => true", ".shared .. => false"),
                    (
                        "paragraphFailure reader block.text offset",
                        "paragraphFailure reader block.text none",
                    ),
                    ("if outside || empty then", "if outside && empty then"),
                    (
                        "(headingFailure,0,sourceEnd reader block.text)",
                        "(headingFailure,0,0)",
                    ),
                    (".inl (block.id,problem)", ".inl (block.id,(problem.1,0,0))"),
                ],
            ),
        ]);
    }

    #[test]
    fn paragraph_limit_models_preserve_the_boundaries_and_earlier_errors() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire/ParagraphLimits.lean",
            &[
                (
                    "if constructs > 4096 then some constructsCode",
                    "if constructs ≥ 4096 then some constructsCode",
                ),
                (
                    "if stops > 4096 then some stopsCode",
                    "if stops ≥ 4096 then some stopsCode",
                ),
                (
                    "(constructItems input).length",
                    "(inputItems input \"tab_stops\").length",
                ),
                (
                    "(String.ofList (inputChars input)).utf8ByteSize",
                    "(inputChars input).length",
                ),
                ("(refusedCode,point,point)", "(refusedCode,point,point + 1)"),
                (
                    "(code,0,sourceEnd reader input)",
                    "(code,1,sourceEnd reader input)",
                ),
                (".inl (block.id,reason)", ".inl (block.id,(reason.1,0,0))"),
                (
                    ".error message => .inl message",
                    ".error message => .inl id",
                ),
                (
                    "paragraphResponse reader id failure",
                    "paragraphResponse reader id (failure.1,0,0)",
                ),
            ],
        )]);
    }

    #[test]
    fn paragraph_limits_follow_the_builder_and_preserve_both_endpoints() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine/protocol.rs",
                &[
                    (
                        "constructs > CompositionLimits::DEFAULT_MAX_CONSTRUCTS",
                        "constructs >= CompositionLimits::DEFAULT_MAX_CONSTRUCTS",
                    ),
                    (
                        "tab_stops > CompositionLimits::DEFAULT_MAX_TAB_STOPS",
                        "tab_stops >= CompositionLimits::DEFAULT_MAX_TAB_STOPS",
                    ),
                    (
                        "Some(\"compose.construct-limit\")",
                        "Some(\"compose.tab-stop-limit\")",
                    ),
                    (
                        "Some(\"compose.tab-stop-limit\")",
                        "Some(\"compose.construct-limit\")",
                    ),
                    (
                        "paragraph_limit(paragraph.constructs().len(), paragraph.tab_stops().len())",
                        "paragraph_limit(paragraph.tab_stops().len(), paragraph.constructs().len())",
                    ),
                    (
                        "0..paragraph.text().source().len()",
                        "0..paragraph.text().clusters().len()",
                    ),
                    (
                        "Ok((admit_paragraph(paragraph)?, style))",
                        "Ok((paragraph, style))",
                    ),
                ],
            ),
            (
                "crates/jlreq-core/src/limits.rs",
                &[
                    (
                        "DEFAULT_MAX_CONSTRUCTS: usize = 4_096",
                        "DEFAULT_MAX_CONSTRUCTS: usize = 4_097",
                    ),
                    (
                        "DEFAULT_MAX_TAB_STOPS: usize = 4_096",
                        "DEFAULT_MAX_TAB_STOPS: usize = 4_095",
                    ),
                    ("constructs: Self::DEFAULT_MAX_CONSTRUCTS", "constructs: 0"),
                    ("tab_stops: Self::DEFAULT_MAX_TAB_STOPS", "tab_stops: 0"),
                ],
            ),
            (
                "crates/jlreq-core/src/paragraph.rs",
                &[
                    (
                        "    pub fn constructs(&self) -> &[Construct] {\n        &self.constructs\n    }",
                        "    pub fn constructs(&self) -> &[Construct] {\n        &[]\n    }",
                    ),
                    (
                        "    pub fn tab_stops(&self) -> &[TabStop] {\n        &self.tab_stops\n    }",
                        "    pub fn tab_stops(&self) -> &[TabStop] {\n        &[]\n    }",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn measured_paragraphs_read_ordered_fields_and_preserve_the_cluster_domain() {
        wire_rejects(&[
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "a ≤ 2147483647 ∧ b ≤ 2147483647",
                        "a ≤ 2147483647 ∧ b < 2147483647",
                    ),
                    (
                        "(noteField \"advance\" value) &&\n    inputOverride",
                        "(noteField \"range\" value) &&\n    inputOverride",
                    ),
                    (
                        "(savedFrame reader) value \"frame\"",
                        "(savedFrame reader) value \"role\"",
                    ),
                    (
                        "sourceCoverage reader chars (items.map noteInterval)",
                        "sourceCoverage reader chars (items.reverse.map noteInterval)",
                    ),
                    (
                        "(signedField size \"inline\") (signedField size \"block\")",
                        "(signedField size \"block\") (signedField size \"inline\")",
                    ),
                    (
                        "measuredCheck reader (settings true)",
                        "measuredCheck reader (settings false)",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "non_negative_i32(cluster.get(\"advance\"), \"cluster advance\")?;",
                        "positive_i32(cluster.get(\"advance\"), \"cluster advance\")?;",
                    ),
                    (
                        "if let Some(value) = cluster.get(\"role\") {",
                        "if let Some(value) = cluster.get(\"frame\") {",
                    ),
                    (
                        "if start >= end {\n        return Err(format!(\"{name} must be non-empty and ordered\").into());",
                        "if start > end {\n        return Err(format!(\"{name} must be non-empty and ordered\").into());",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn bounded_messages_preserve_every_nested_source_and_signed_offset() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "decide ((String.ofList chars).utf8ByteSize ≤ 4194304)",
                    "decide ((String.ofList chars).utf8ByteSize < 4194304)",
                ),
                (
                    "fields.map fun field => boundedDatum field.2",
                    "fields.map fun _ => true",
                ),
                (
                    "(items.map boundedDatum).all id",
                    "(items.map boundedDatum).any id",
                ),
                (
                    "decide (-9223372036854775808 ≤ n ∧ n < 9223372036854775808)",
                    "decide (-9223372036854775808 ≤ n ∧ n ≤ 9223372036854775808)",
                ),
                (
                    "boundedDatum value && uniqueKeys value && integerValues value",
                    "boundedDatum value && integerValues value",
                ),
                (
                    "if s.bytes.length = 1048576 then stop s",
                    "if s.bytes.length > 1048576 then stop s",
                ),
                (
                    "let scalar ← jsonEscape tail\n      let body ← jsonStringBody scalar.rest",
                    "let scalar ← jsonEscape tail\n      let body ← jsonStringBody tail",
                ),
            ],
        )]);
    }

    #[test]
    fn measured_cluster_spans_retain_the_byte_limit_and_both_scalar_boundaries() {
        wire_rejects(&[
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "if code < 128 then 1 else if code < 2048 then 2",
                        "if code < 128 then 1 else if code ≤ 2048 then 2",
                    ),
                    (
                        "decide (byte < 128 ∨ byte ≥ 192)",
                        "decide (byte ≤ 128 ∨ byte ≥ 192)",
                    ),
                    (
                        "(source.toByteArray.extract 0 offset).validateUTF8",
                        "(source.toByteArray.extract 1 offset).validateUTF8",
                    ),
                    (
                        "spans.map (fun pair => pair.2 - pair.1)",
                        "spans.map (fun pair => pair.2 - pair.2)",
                    ),
                    (
                        "previous == pair.1 && pair.1 < pair.2 &&",
                        "previous ≤ pair.1 && pair.1 < pair.2 &&",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "if start != expected_start || end > source.len() {",
                        "if start < expected_start || end > source.len() {",
                    ),
                    (
                        "if !source.is_char_boundary(start) || !source.is_char_boundary(end) {\n            return Err(\"cluster range",
                        "if !source.is_char_boundary(start) && !source.is_char_boundary(end) {\n            return Err(\"cluster range",
                    ),
                    (
                        "if expected_start != source.len() {",
                        "if expected_start > source.len() {",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn block_readers_preserve_heading_options_endnote_anchors_and_inherited_measures() {
        wire_rejects(&[
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "rustEndnoteIndent : Nat := 2",
                        "rustEndnoteIndent : Nat := 3",
                    ),
                    (
                        "if cut then [\"spacing\",\"compact_foot\"] else []",
                        "if cut then [] else [\"spacing\",\"compact_foot\"]",
                    ),
                    (
                        "if !validBlockSpan reader columns first then",
                        "if validBlockSpan reader columns first then",
                    ),
                    (
                        "if !freshGeometry reader fields then",
                        "if freshGeometry reader fields then",
                    ),
                    (
                        "readBlocks reader check frame rest",
                        "readBlocks reader check frame []",
                    ),
                    ("let text ← check prepared.text", "let text ← check .null"),
                    (
                        "if prepared.endnote && emptySource prepared.text then",
                        "if prepared.endnote && !emptySource prepared.text then",
                    ),
                    (
                        "frameRun reader (blockAnswer reader check next)",
                        "frameRun reader (blockAnswer .spec check next)",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "2 => format.indent = Some(Indent::Two),",
                        "3 => format.indent = Some(Indent::Two),",
                    ),
                    (
                        "if fields.contains_key(\"line_extent\") || fields.contains_key(\"writing_mode\")",
                        "if fields.contains_key(\"line_extent\") && fields.contains_key(\"writing_mode\")",
                    ),
                    (
                        "paragraph.insert(\"writing_mode\".to_owned(), Value::from(mode))",
                        "paragraph.insert(\"writing_mode\".to_owned(), Value::Null)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn document_fields_select_one_grid_or_line_extent_before_the_first_block() {
        wire_rejects(&[
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "rustFrameConflict (page extent : Bool) : Bool := page == extent",
                        "rustFrameConflict (page extent : Bool) : Bool := page != extent",
                    ),
                    (
                        "if !documentKeys request then",
                        "if documentKeys request then",
                    ),
                    (
                        "if savedMeasure reader .dimension width then",
                        "if savedMeasure reader .extent width then",
                    ),
                    (
                        "let .array blocks := noteField \"blocks\" request",
                        "let .array blocks := noteField \"notes\" request",
                    ),
                    (
                        "recordedRun reader (frameAnswer reader next)",
                        "recordedRun reader (frameAnswer .spec next)",
                    ),
                    (
                        "next line id (.document request frame)",
                        "next line id (.paragraph request)",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "document.contains_key(\"page\") == document.contains_key(\"line_extent\")",
                        "document.contains_key(\"page\") != document.contains_key(\"line_extent\")",
                    ),
                    (
                        ".map(|item| paragraph_block(item, mode, measure))",
                        ".map(|item| paragraph_block(item, mode, 1))",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn the_page_constructor_reads_the_six_fields_before_references() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                ("let em = count(\"em\",", "let em = gap(\"em\","),
                (
                    "let column_gap = gap(\"column_gap\",",
                    "let column_gap = count(\"column_gap\",",
                ),
                (
                    "count(\"lines_per_column\", \"invalid page lines_per_column\")",
                    "count(\"columns\", \"invalid page lines_per_column\")",
                ),
                (
                    "\"invalid page characters_per_line\"",
                    "\"invalid page columns\"",
                ),
                (
                    "gap(\"line_gap\", \"invalid page line_gap\")",
                    "gap(\"column_gap\", \"invalid page line_gap\")",
                ),
                (
                    "checked_grid(crate::protocol::BodyGrid {",
                    "checked_grid(fields)",
                ),
                ("None => Ok(&[]),", "None => Err(\"missing\".into()),"),
                (
                    "document_items(document, \"notes\", \"invalid notes\")",
                    "document_items(document, \"notes\", \"invalid tables\")",
                ),
                ("check_anchors(&input)?;", ""),
                (
                    "input.blocks.iter().any(|block| !ids.insert(block.id))",
                    "input.blocks.iter().any(|block| ids.insert(block.id))",
                ),
                (
                    "marks.insert((block.id, first));",
                    "marks.insert((block.id, 0));",
                ),
                (
                    "if !marks.contains(&(note.target, note.byte))",
                    "if marks.contains(&(note.target, note.byte))",
                ),
                (
                    "if !marks.contains(&(figure.target, figure.byte))",
                    "if marks.contains(&(figure.target, figure.byte))",
                ),
                (
                    "if !marks.contains(&(table.mark.target, table.mark.byte))",
                    "if marks.contains(&(table.mark.target, table.mark.byte))",
                ),
            ],
        )]);
    }

    #[test]
    fn document_elements_reject_hidden_and_invalid_anchor_fields() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "read_anchor(required(fields, \"anchor\")?)?;\n    let size =",
                    "read_anchor(required(fields, \"id\")?)?;\n    let size =",
                ),
                (
                    "let byte = offset(anchor.get(\"offset\"), \"anchor offset\")?;",
                    "let byte = 0;",
                ),
                ("if rows.is_empty() {", "if !rows.is_empty() {"),
                ("\"invalid block id\"", "\"invalid block\""),
                (
                    "note_input(item, page, mode, false)",
                    "note_input(item, page, \"horizontal-tb\", false)",
                ),
                (
                    "note_input(item, page, mode, true)",
                    "note_input(item, page, \"horizontal-tb\", true)",
                ),
                (
                    "let paragraph = measured_text(text, mode, measure)?;",
                    "let paragraph = measured_text(text, mode, 1)?;",
                ),
                (
                    "non_empty_string(measured.get(\"source\"), \"footnote source\")?;",
                    "",
                ),
                (
                    "\"block text cannot override document geometry\"",
                    "\"block text override\"",
                ),
                (
                    "let heading = block_heading(block).map_err",
                    "let heading = block_heading(&Map::new()).map_err",
                ),
                (
                    "let [inside, outside] = array(ratio,",
                    "let [outside, inside] = array(ratio,",
                ),
                (
                    ".map_or(Ok(9), |n| positive_i32(Some(n), \"minimum_cells\"))?;",
                    ".map_or(Ok(8), |n| positive_i32(Some(n), \"minimum_cells\"))?;",
                ),
                ("if choice == \"move\" {", "if choice == \"keep\" {"),
                (
                    "crate::protocol::EvenPageEnd::Move",
                    "crate::protocol::EvenPageEnd::Keep",
                ),
                (
                    "non_empty_string(fields.get(\"id\"), \"table id\")?",
                    "string(fields.get(\"id\"), \"table id\")?",
                ),
            ],
        )]);
    }

    #[test]
    fn label_preparation_keeps_objects_beside_the_correct_page() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/sample_engine.rs",
            &[
                ("odd_head: odd,", "odd_head: even,"),
                ("folio: number,", "folio: None,"),
                (
                    "prepare_labels(copy, &result)?",
                    "prepare_labels(copy, request)?",
                ),
                (
                    "objects: page_objects(result)?",
                    "objects: PageObjects::new()",
                ),
            ],
        )]);
    }

    #[test]
    fn label_measurements_and_blank_pages_are_checked() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "labels.get(\"odd_head\").map(running_head)",
                    "labels.get(\"even_head\").map(running_head)",
                ),
                (
                    ".and_then(|page| page.get(\"labels\"))",
                    ".and_then(|_| None)",
                ),
                (
                    "copy.even.is_some() || number.is_none()",
                    "copy.even.is_some() && number.is_none()",
                ),
                ("copy.odd.is_none()", "copy.odd.is_some()"),
                (
                    "inline: positive_i32(size.get(\"inline\"), \"inline\")?",
                    "inline: positive_i32(size.get(\"block\"), \"inline\")?",
                ),
                (
                    "block: positive_i32(size.get(\"block\"), \"block\")?",
                    "block: positive_i32(size.get(\"inline\"), \"block\")?",
                ),
                (
                    "dimensions(value, \"label size\")",
                    "dimensions(value, \"illustration size\")",
                ),
                (
                    "dimensions(required(fields, \"size\")?, \"illustration size\")?",
                    "dimensions(required(fields, \"size\")?, \"label size\")?",
                ),
                (
                    "(heads, number, style, exceptions)",
                    "(heads, None, style, exceptions)",
                ),
                ("if blank {", "if !blank {"),
                (
                    "validate_labels(page, columns.is_empty())?;",
                    "validate_labels(page, false)?;",
                ),
                (
                    "i32_value(label.get(\"x\"), \"label x\")",
                    "non_negative_i32(label.get(\"x\"), \"label x\")",
                ),
                (
                    "i32_value(label.get(\"y\"), \"label y\")",
                    "i32_value(label.get(\"x\"), \"label y\")",
                ),
                (
                    "| \"layout.label-does-not-fit\"",
                    "| \"layout.line-does-not-fit\"",
                ),
            ],
        )]);
    }

    #[test]
    fn label_positions_use_the_configured_page_edges() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "Some(\"top-center\") => Ok(LabelPosition::TopCenter)",
                    "Some(\"top-center\") => Ok(LabelPosition::TopOuter)",
                ),
                (
                    "Some(\"fore-edge\") => Ok(LabelPosition::ForeEdge)",
                    "Some(\"fore-edge\") => Ok(LabelPosition::BottomOuter)",
                ),
                (
                    "Some(v) if v == \"one-and-half\" => true",
                    "Some(v) if v == \"one-and-half\" => false",
                ),
            ],
        )]);
    }

    #[test]
    fn the_sample_engine_applies_the_requested_label_style() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/sample_engine.rs",
            &[
                (
                    "measured_position(style.header)",
                    "measured_position(style.footer)",
                ),
                (
                    "LabelPosition::ForeEdge => jlreq_core::LabelPosition::ForeEdge",
                    "LabelPosition::ForeEdge => jlreq_core::LabelPosition::TopOuter",
                ),
                ("heads.odd.map(read_head)", "heads.even.map(read_head)"),
                ("heads.even.map(read_head)", "heads.odd.map(read_head)"),
                (
                    "layout.with_inset(inset == protocol::OuterInset::OneEm)",
                    "layout.with_inset(inset == protocol::OuterInset::Flush)",
                ),
                (
                    "layout.with_gap(jlreq_core::BlockExtent::from_units(value))",
                    "layout.with_gap(jlreq_core::BlockExtent::zero())",
                ),
                (
                    "number)\n            .with_positions(header, footer)",
                    "number)\n            .with_positions(footer, header)",
                ),
                ("layout.with_narrow_pair()", "layout"),
                ("[odd, even].map(|head|", "[even, odd].map(|head|"),
                (
                    "layout = layout.allow_adjacent_numbers();",
                    "layout = layout.with_narrow_pair();",
                ),
                ("size)| size), number)", "size)| size), None)"),
            ],
        )]);
    }

    #[test]
    fn document_constraints_separate_fatal_errors_from_refusals() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/sample_engine.rs",
            &[
                ("body.chain(notes)", "notes.chain(body)"),
                ("body.chain(notes)", "body"),
                ("parse_request(paragraph) {", "parse_request(first) {"),
                (
                    "if let Err(Unanswered::Invalid(error)) = parse_request(paragraph)",
                    "if let Ok(error) = parse_request(paragraph)",
                ),
            ],
        )]);
    }

    #[test]
    fn headings_require_valid_spacing_and_body_marks() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "if block.heading.is_some() {",
                        "if block.heading.is_none() {",
                    ),
                    (
                        "kind == \"cut-in-heading\").map(Some)",
                        "kind == \"run-in-heading\").map(Some)",
                    ),
                    (
                        "value.as_bool().ok_or(\"invalid compact_foot\")",
                        "value.as_bool().ok_or(\"invalid compact\")",
                    ),
                    (
                        "length(spacing, \"line_gap\")?",
                        "length(spacing, \"indent\")?",
                    ),
                    (
                        "length(spacing, \"indent\")?",
                        "length(spacing, \"line_gap\")?",
                    ),
                    (
                        "non_negative_i32(Some(width), \"gap\")",
                        "positive_i32(Some(width), \"gap\")",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[(
                    "if block.2.1 then [] else startsOf",
                    "if !block.2.1 then [] else startsOf",
                )],
            ),
        ]);
    }

    #[test]
    fn replay_checks_measurement_sources_and_block_identity() {
        let replay = "crates/jlreq/src/replay.rs";
        grid_rejects(&[
            (replay, "if has_page {", "if !has_page {"),
            (
                replay,
                "page.iter().any(Option::is_some)",
                "page.iter().all(Option::is_some)",
            ),
            (replay, "|| parallel::present(fields);", ";"),
        ]);
        wire_rejects(&[(
            replay,
            &[
                (".get(BlockField::Id)", ".get(BlockField::Range)"),
                (".get(BlockField::Range)", ".get(BlockField::Id)"),
            ],
        )]);
    }

    #[test]
    fn replay_requires_matching_inline_heading_roles_and_distances() {
        wire_rejects(&[
            (
                "crates/jlreq/src/replay.rs",
                &[
                    (
                        "role: read_role(&fields)?",
                        "role: crate::document::BlockRole::Body",
                    ),
                    (
                        "if let Some(title) = block.inline_heading()",
                        "if let Some(title) = block.heading()",
                    ),
                    ("if title.is_cut_in()", "if !title.is_cut_in()"),
                    (
                        "field_i32(out, BlockField::Indent, raw_inline_extent(indent));",
                        "field_i32(out, BlockField::Indent, 0);",
                    ),
                    (
                        "if title.uses_compact_foot()",
                        "if !title.uses_compact_foot()",
                    ),
                    (
                        "(None, Some(title), None, None, None, None)",
                        "(None, Some(title), Some(_), None, None, None)",
                    ),
                    (
                        "Some(\"run-in\") if compact.is_none()",
                        "Some(\"run-in\") if compact.is_some()",
                    ),
                    ("Some(title.with_compact_foot()?)", "Some(title)"),
                    (
                        "title.with_gap(inline_extent(number(width)?))?",
                        "title.with_gap(inline_extent(0))?",
                    ),
                    (
                        "inline_extent(number(x)?), block_extent(number(y)?)",
                        "inline_extent(number(y)?), block_extent(number(x)?)",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    ("cut || compact.isNone", "cut || compact.isSome"),
                    ("some (.inl t)", "some (.inl (!t))"),
                ],
            ),
        ]);
    }

    #[test]
    fn spanning_headings_require_an_interior_start_and_a_complete_measure() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                "columns < 2_i32",
                "columns < 1_i32",
            ),
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                "column < 0_i32",
                "column <= 0_i32",
            ),
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                "self.requested.unwrap_or(0) <= last",
                "self.requested.unwrap_or(0) < last",
            ),
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                ".grid_span(self.columns, grid.column_gap())",
                ".grid_span(self.columns, InlineExtent::zero())",
            ),
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                "(0_i32..grid.columns())",
                "(1_i32..grid.columns())",
            ),
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                "(0_i32..grid.lines_per_column())",
                "(0_i32..=grid.lines_per_column())",
            ),
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                "column > 0_i32 &&",
                "column > 1_i32 &&",
            ),
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                "line < grid.lines_per_column()",
                "line <= grid.lines_per_column()",
            ),
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                "column.checked_sub(i32::from(earlier))?",
                "column.checked_add(i32::from(earlier))?",
            ),
            (
                "crates/jlreq-core/src/region/grid/spanning.rs",
                "start.min(last)",
                "start.max(last)",
            ),
        ]);
    }

    #[test]
    fn spanning_headings_turn_body_lines_and_retain_every_source_index() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "self.with_heading(index, heading.heading())?",
                "self.with_heading(0, heading.heading())?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "self.first.used.checked_add(rows)?",
                "self.first.used.checked_sub(rows)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "index >= self.count",
                "index > self.count",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "index.checked_div(self.rows)?",
                "index.checked_rem(self.rows)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "index.checked_rem(self.rows)?",
                "index.checked_div(self.rows)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "self.first.used.checked_add(offset)?",
                "offset",
            ),
        ]);
    }

    #[test]
    fn spanning_headings_protect_every_covered_column() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "(first..end).contains(&at.ordinal)",
                "(first..=end).contains(&at.ordinal)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "at.used.max(used)",
                "at.used.min(used)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "self.remember(plan.grid, span, after)?",
                "self.remember(plan.grid, span, at)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "(after.ordinal, fold.through, after.used)",
                "(after.ordinal, fold.through, 0)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "if fixed.ordinal > first",
                "if fixed.ordinal < first",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "if start < through && first < end",
                "if start <= through && first < end",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                ".filter(|&&(col, _)| col >= first)",
                ".filter(|&&(col, _)| col > first)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "count.div_ceil(columns)",
                "count / columns",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "bottom < lines",
                "bottom <= lines",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "fold.through <= page_end",
                "fold.through < page_end",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "next.checked_add(offset)?",
                "page.checked_add(offset)?",
            ),
        ]);
    }

    #[test]
    fn spanning_headings_protect_previous_reservations_when_balancing() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                "s.columns() == self.grid.columns()",
                "s.columns() != self.grid.columns()",
            ),
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                "slot.used == 0_i32);",
                "slot.used != 0_i32);",
            ),
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                "protected = blocks.get(index)?.positions.first()?.page();",
                "protected = 0;",
            ),
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                ".filter(|p| p.page() > protected)\n            .try_fold",
                ".filter(|p| p.page() >= protected)\n            .try_fold",
            ),
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                ".filter(|p| p.page() > protected)\n            .enumerate()",
                ".filter(|p| p.page() >= protected)\n            .enumerate()",
            ),
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                "start.ordinal < first",
                "start.ordinal > first",
            ),
        ]);
    }

    #[test]
    fn span_fields_require_the_same_column_decision() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "!block.contains_key(\"column_span\") && !block.contains_key(\"first_column\")",
                        "!block.contains_key(\"column_span\") || !block.contains_key(\"first_column\")",
                    ),
                    (
                        "positive_i32(block.get(\"column_span\"), \"column_span\")?",
                        "positive_i32(block.get(\"line_span\"), \"column_span\")?",
                    ),
                    ("if columns < 2 {", "if columns < 1 {"),
                    (
                        "if let Some(column) = block.get(\"first_column\")",
                        "if let Some(column) = block.get(\"column_span\")",
                    ),
                    (
                        "non_negative_i32(Some(column), \"first_column\")",
                        "positive_i32(Some(column), \"first_column\")",
                    ),
                    (
                        "Ok(Some(Heading::Spanning(spanning)))",
                        "Ok(Some(Heading::Block(heading)))",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "if first.isSome then none else some true",
                        "if first.isSome then some true else none",
                    ),
                    (
                        "2 ≤ width ∧ width < 2147483648 ∧ 0 ≤ offset",
                        "1 ≤ width ∧ width < 2147483648 ∧ 0 ≤ offset",
                    ),
                    (
                        "0 ≤ offset ∧ offset < 2147483648",
                        "0 < offset ∧ offset < 2147483648",
                    ),
                    (
                        "decide (offset ≤ columns - width)",
                        "decide (offset < columns - width)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn span_fields_reach_page_search_and_refusals() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "heading.with_first_column(first)?",
                "heading.with_first_column(0)?",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "block.heading.map(heading).transpose()",
                "None",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "title.with_compact_foot()?",
                "title",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "MeasuredHeading::Spanning(h) if h.measure(grid).is_none()",
                "MeasuredHeading::Spanning(h) if h.measure(grid).is_some()",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "source.is_empty() || outside",
                "source.is_empty() && outside",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "plan.with_spanning_heading(index, title)",
                "plan.with_heading(index, title.heading())",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "|| matches!(block.heading, Some(super::validation::Heading::Spanning(_)))",
                "&& matches!(block.heading, Some(super::validation::Heading::Spanning(_)))",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "return Ok(refusal(block.id, code, 0..source.len()))",
                "return Ok(refusal(block.id, code, 0..0))",
            ),
        ]);
    }

    #[test]
    fn spanning_headings_keep_only_possible_start_columns() {
        let same_column = "entry.0 == key";
        grid_rejects(&[
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "decide (start ≤ min column last)",
                "decide (start < min column last)",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "min (if used < lines - used then col - 1 else col) last",
                "min (if used ≤ lines - used then col - 1 else col) last",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                ".retain(|&(column, _)| column >= first)",
                ".retain(|&(column, _)| column > first)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "let key = ordinal.min(last);",
                "let key = ordinal.max(last);",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "span.first_column(grid, column, line)?",
                "span.first_column(grid, column, 0)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "if ordinal < first {",
                "if ordinal <= first {",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                same_column,
                "entry.1 == key",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                same_column,
                "entry.0 != key",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "*count = count.checked_add(1)?;",
                "*count = count.checked_add(2)?;",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "total.checked_add(*amount)",
                "total.checked_add(1)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "plan.spans.range(index..).next()",
                "plan.spans.range(index..).next_back()",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "span.requested_column().unwrap_or(last)",
                "span.requested_column().unwrap_or(0)",
            ),
        ]);
    }

    #[test]
    fn saved_column_spans_reject_missing_or_inverted_fields() {
        wire_rejects(&[
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "(columnDecision 0 (some w) first).isSome",
                        "(columnDecision 0 (some w) first).isNone",
                    ),
                    ("some (h,w,first)", "some (h,w,none)"),
                ],
            ),
            (
                "crates/jlreq/src/replay.rs",
                &[
                    (
                        "field_i32(out, BlockField::Columns, span.columns())",
                        "field_i32(out, BlockField::Columns, heading.line_span())",
                    ),
                    (
                        "field_i32(out, BlockField::FirstColumn, start)",
                        "field_i32(out, BlockField::FirstColumn, 0)",
                    ),
                    (
                        "fields.get(BlockField::FirstColumn)",
                        "fields.get(BlockField::Start)",
                    ),
                    (
                        "fields.get(BlockField::Columns)",
                        "fields.get(BlockField::Span)",
                    ),
                    (
                        "columns.is_some() || first.is_some()",
                        "columns.is_some() && first.is_some()",
                    ),
                    (
                        "let Some(columns) = columns else {\n        if first.is_some()",
                        "let Some(columns) = columns else {\n        if first.is_none()",
                    ),
                    (
                        "crate::SpanningHeading::new(heading, number(columns)?)",
                        "crate::SpanningHeading::new(heading, number(span)?)",
                    ),
                    (
                        "title.with_first_column(number(index)?)?",
                        "title.with_first_column(0)?",
                    ),
                    (
                        "Ok(Some(BlockRole::Spanning(title)))",
                        "Ok(Some(BlockRole::Heading(heading)))",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn saved_column_spans_preserve_source_and_paint_order() {
        grid_rejects(&[
            (
                "crates/jlreq/src/engine/layout.rs",
                "if let Some(title) = block.spanning_heading() {",
                "if let Some(title) = block.heading() {",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "pages.with_spanning_heading(index, title)?",
                "pages.with_spanning_heading(0, title)?",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "!self.lines.is_sorted_by_key(|line| line.range.start)",
                "!self.footnotes.is_empty()",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "r.position.page(),\n                r.position.column(),",
                "r.position.column(),\n                r.position.page(),",
            ),
        ]);
    }

    #[test]
    fn illustrated_text_advances_exactly_to_the_reserved_band() {
        grid_rejects(&[
            (WRAPPING, "band.first < 0_i32", "band.first <= 0_i32"),
            (WRAPPING, "band.first >= band.end", "band.first > band.end"),
            (
                WRAPPING,
                "band.end > self.grid.lines_per_column()",
                "band.end >= self.grid.lines_per_column()",
            ),
            (WRAPPING, "band.intersects(at.used, after.used)", "true"),
            (
                WRAPPING,
                "'place: for _ in 0..=active.len()",
                "'place: loop",
            ),
            (FIGURE, "self.line..until", "self.line..=until"),
            (
                FIGURE,
                "self.line = line.checked_add(1)?",
                "self.line = line",
            ),
            (FIGURE, "self.slot.checked_add(1)?", "self.slot"),
        ]);
    }

    #[test]
    fn table_continuation_retries_are_bounded_by_edges_and_rows() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "self.reserved.len().checked_mul(2)?",
                "self.reserved.len()",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/tables.rs",
                "self.after.used == 0_i32 && self.remaining.is_none()",
                "false",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/tables.rs",
                "attempts.next()?;",
                "",
            ),
            (TABLE, "for _ in table.rows {", "loop {"),
        ]);
    }

    #[test]
    fn heading_reservations_control_each_table_continuation() {
        grid_rejects(&[
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "start ≤ column ∧ column < stop",
                "start ≤ column ∧ column ≤ stop",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "max height (reservedRow column rest)",
                "min height (reservedRow column rest)",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "if column < start then start else boundary",
                "if column ≤ start then start else boundary",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "if column < stop then stop else boundary",
                "if column ≤ stop then stop else boundary",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "(first..end).contains(&at.ordinal)",
                "(first..=end).contains(&at.ordinal)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "at.used = at.used.max(used);",
                "at.used = at.used.min(used);",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "[first, end]",
                "[end, end]",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "edge.checked_sub(column)?",
                "column.checked_sub(edge)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "first.ordinal.checked_add(distance.get())?",
                "first.ordinal",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "remaining.is_none() && at.used > 0_i32",
                "remaining.is_some() && at.used > 0_i32",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "self.start(PageSlot { used: 0, ..at }) == at",
                "self.start(PageSlot { used: 0, ..at }) != at",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "cost.checked_mul(count)?",
                "cost.checked_add(count)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "self.start(next), cost",
                "next, cost",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/tables.rs",
                "spans.carry(plan, self.after, self.remaining)?",
                "spans.carry(plan, self.after, None)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/tables.rs",
                "self.advance(plan, spans)?;\n                continue;",
                "self.advance(plan, spans)?;\n                break;",
            ),
        ]);
    }

    #[test]
    fn footnote_columns_require_progress_and_retain_unplaced_rows() {
        grid_rejects(&[
            (
                RESERVATIONS,
                "for _ in 0..spans.placement_attempts(1)? {",
                "loop {",
            ),
            (NOTES, "progress != text.end()", "progress == text.end()"),
            (NOTES, ".filter(|next| *next != progress)", ""),
            (NOTES, "bodies.checked_add(notes)?", "bodies"),
            (
                RESERVATIONS,
                ".filter(|ordinal| *ordinal > first.ordinal)",
                "",
            ),
            (NOTES, "(at != start).then_some(at)", "Some(start)"),
            (
                NOTES,
                "note.take(space, first) else {\n                    break;",
                "note.take(space, first) else {\n                    continue;",
            ),
            (
                RESERVATIONS,
                "if !self.above_notes(at, Some(left), false) {\n                return Some(first);",
                "if !self.above_notes(at, Some(left), false) {\n                continue;",
            ),
        ]);
    }

    #[test]
    fn footnote_search_stops_on_placement_or_an_empty_column_refusal() {
        grid_rejects(&[
            (
                ELEMENTS,
                "!self.occupied() && self.deferred.is_none()",
                "false",
            ),
            (ELEMENTS, "for _ in 0..=table.row_count() {", "loop {"),
            (
                RESERVATIONS,
                "..position\n                });\n                return Some(());",
                "..position\n                });\n                continue;",
            ),
        ]);
    }

    #[test]
    fn carried_notes_require_a_fresh_separator_below_each_heading() {
        grid_rejects(&[
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "admitNote true free (span em (reservedRow column walls) gap) gap depth",
                "admitNote false free (span em (reservedRow column walls) gap) gap depth",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "span em (reservedRow column walls) gap",
                "span em 0 gap",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "(reservedRow column walls) gap) gap depth",
                "(reservedRow column walls) 0) gap depth",
            ),
            (
                RESERVATIONS,
                "out.at.used == 0_i32 && out.remaining.is_none()",
                "out.at.used != 0_i32 && out.remaining.is_none()",
            ),
            (
                RESERVATIONS,
                "spans.carry(self, out.at, out.remaining)?",
                "spans.carry(self, out.at, None)?",
            ),
            (
                RESERVATIONS,
                "out.slack = out.slack.checked_add(cost)?;",
                "out.slack = cost;",
            ),
            (
                RESERVATIONS,
                "out.remaining = Some(left);",
                "out.remaining = Some(before);",
            ),
            (
                RESERVATIONS,
                "self.insert_note_line(&mut out, (position, line), spans)?;",
                "self.insert_note_line(&mut out, (position, line), &SpanColumns::default())?;",
            ),
        ]);
    }

    #[test]
    fn picture_search_requires_the_first_opening() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "while !fits(next)",
                "while fits(next)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "self.edge_distance(next.ordinal)?",
                "self.edge_distance(at.ordinal)?",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "last < reservedRow column walls then",
                "last ≤ reservedRow column walls then",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "firstOpening (columnRun column boundary walls) boundary last walls",
                "firstOpening boundary boundary last walls",
            ),
        ]);
    }

    #[test]
    fn a_shift_requires_the_destination_floor_and_room() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                "let offset = self.used.checked_sub(first)?;",
                "let offset = self.used.checked_add(first)?;",
            ),
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                "floor.checked_add(offset)?",
                "floor.checked_sub(offset)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "let floor = self.start(at.next()?).used;",
                "let floor = at.next()?.used;",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "after.used <= plan.grid.lines_per_column()",
                "after.used < plan.grid.lines_per_column()",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "floor + (slot - first)",
                "floor + slot + first",
            ),
        ]);
    }

    #[test]
    fn the_heading_after_a_span_must_leave_room() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "let mut first = self.start(placed.0.at);",
                "let mut first = placed.0.at;",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "heading.start() != HeadingStart::Auto",
                "heading.start() == HeadingStart::Auto",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "heading.line_span() >= plan.grid.lines_per_column()",
                "heading.line_span() > plan.grid.lines_per_column()",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "if automatic then lines - slots - 1 else 0",
                "if automatic then lines - slots else 0",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "firstOpening column boundary (headingLimit lines slots automatic) walls",
                "firstOpening column boundary (headingLimit lines slots true) walls",
            ),
        ]);
    }

    #[test]
    fn spanning_headings_exclude_reserved_pictures_and_keep_the_side() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "self.through <= slot.ordinal",
                "self.through < slot.ordinal",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "(first..through).contains(&entry.ordinal)",
                "(first..=through).contains(&entry.ordinal)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "first_slot.used.max(slot.used)",
                "first_slot.used.min(slot.used)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "matches!(policy, HeadingStart::Recto | HeadingStart::Verso)",
                "matches!(policy, HeadingStart::Recto)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/spanning.rs",
                "candidate.checked_add(stride)?",
                "candidate.checked_add(1)?",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "if first ≤ column ∧ column < stop then max base depth",
                "if first ≤ column ∧ column ≤ stop then max base depth",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "page + (if paired then 2 else 1)",
                "page + (if paired then 1 else 2)",
            ),
        ]);
    }

    #[test]
    fn numbers_require_actual_adjacency_on_the_facing_edge() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "reaches && along < self.end",
                "reaches && along <= self.end",
            ),
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "self.end && self.start < along.advanced_by(span)",
                "self.end && self.start <= along.advanced_by(span)",
            ),
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "across < self.limit && last >= self.limit",
                "across < self.limit && last > self.limit",
            ),
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "across <= WideOffset::zero() && last > WideOffset::zero()",
                "across < WideOffset::zero() && last > WideOffset::zero()",
            ),
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "end: start.advanced_by(WideExtent::from_extent(number.inline()))",
                "end: start",
            ),
            (
                "crates/jlreq-core/src/axis.rs",
                "let (along, across) = if fore",
                "let (along, across) = if !fore",
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                "Self::physical_size(mode, self.size)",
                "Self::physical_size(WritingMode::HorizontalTb, self.size)",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "else across < limit ∧ limit ≤ across + depth) ∧\n    along < stop ∧ first < along + span",
                "else across < limit ∧ limit ≤ across + depth) ∧\n    along ≤ stop ∧ first < along + span",
            ),
        ]);
    }

    #[test]
    fn each_anchored_row_consumes_its_placement() {
        let file = "crates/jlreq-conformance/src/footnotes.rs";
        grid_rejects(&[
            (
                file,
                "pending.next().map(|_| row)",
                "pending.peek().map(|_| row)",
            ),
            (
                file,
                "let Some(&item) = pending.peek()",
                "let Some(&item) = pending.next().as_ref()",
            ),
            (
                file,
                "pic.0.byte >= body.range().end",
                "pic.0.byte > body.range().end",
            ),
            (
                file,
                "!body.range().contains(&anchor.byte)",
                "body.range().contains(&anchor.byte)",
            ),
        ]);
    }

    #[test]
    fn document_pages_match_labels_with_every_object_on_that_leaf() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "objects.get(&number).map_or(&[], Vec::as_slice)",
                "objects.get(&1).map_or(&[], Vec::as_slice)",
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "line.get(\"illustration\").or_else(|| line.get(\"table\"))",
                "line.get(\"illustration\")",
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "((coord(\"x\")?, coord(\"y\")?), size)",
                "((coord(\"y\")?, coord(\"x\")?), size)",
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "grid.place_labels_around((mode, number), labels, adjacent)",
                "grid.place_labels_around((mode, number), labels, &[])",
            ),
        ]);
    }

    #[test]
    fn measured_figures_and_tables_share_the_facing_margin() {
        grid_rejects(&[
            (
                "crates/jlreq/src/engine/layout/labels.rs",
                "pictures.chain(tables)",
                "pictures",
            ),
            (
                "crates/jlreq/src/engine/layout/labels.rs",
                "objects.get(&number).map_or(&[], Vec::as_slice)",
                "objects.get(&1).map_or(&[], Vec::as_slice)",
            ),
            (
                "crates/jlreq/src/engine/layout/labels.rs",
                "(bounds.height_26_6(), bounds.width_26_6())",
                "(bounds.width_26_6(), bounds.height_26_6())",
            ),
            (
                "crates/jlreq/src/engine/layout/labels.rs",
                "(bounds.x_26_6(), bounds.y_26_6())",
                "(bounds.y_26_6(), bounds.x_26_6())",
            ),
        ]);
    }

    #[test]
    fn label_overlap_uses_the_same_rule_in_saved_and_measured_pages() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "across < band.1",
                "across <= band.1",
            ),
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "band.0 < across.advanced_by(depth)",
                "band.0 <= across.advanced_by(depth)",
            ),
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "!labels.allow_adjacent && edge.adjacent",
                "labels.allow_adjacent && edge.adjacent",
            ),
            (
                "crates/jlreq/src/pages.rs",
                "labels = labels.allow_adjacent_numbers();",
                "labels = labels.with_narrow_pair();",
            ),
            (
                "crates/jlreq/src/replay.rs",
                "Some(\"overlap\") => true",
                "Some(\"overlap\") => false",
            ),
            (
                "crates/jlreq/src/replay.rs",
                "field_name(out, LabelField::NumberClearance, \"overlap\");",
                "field_name(out, LabelField::NumberClearance, \"adjacent\");",
            ),
        ]);
    }

    #[test]
    fn number_clearance_selects_the_requested_visibility_rule() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[(
                "Some(v) if v == \"overlap\" => true",
                "Some(v) if v == \"overlap\" => false",
            )],
        )]);
    }

    #[test]
    fn label_overlap_excludes_side_contact_in_both_axes() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "&& along < self.end\n            && self.start",
                "&& along <= self.end\n            && self.start",
            ),
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "&& along < self.end\n            && self.start <",
                "&& along < self.end\n            && self.start <=",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "top < across + depth ∧ along < stop",
                "top < across + depth ∧ along ≤ stop",
            ),
        ]);
    }

    #[test]
    fn page_exceptions_preserve_other_labels_and_count_hidden_pages() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "hidden_heads.contains(&number)",
                "hidden_heads.contains(&1)",
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "hidden_numbers.contains(&number)",
                "centered_numbers.contains(&number)",
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "labels = labels.with_positions(header, footer);",
                "labels = labels.with_positions(footer, header);",
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "footer = jlreq_core::LabelPosition::BottomCenter;",
                "footer = jlreq_core::LabelPosition::TopCenter;",
            ),
            (
                "crates/jlreq/src/replay.rs",
                "labels.odd.as_deref()",
                "labels.running_head(1)",
            ),
            (
                "crates/jlreq/src/replay.rs",
                "labels = labels.omit_page_numbers_on(&pages(field)?)?;",
                "labels = labels.omit_running_heads_on(&pages(field)?)?;",
            ),
            (
                "crates/jlreq/src/engine/preparation.rs",
                "copy.odd.as_deref()",
                "copy.running_head(1)",
            ),
            (
                "crates/jlreq/src/engine/layout/labels.rs",
                "labels.number_position(number)",
                "labels.number_position(1)",
            ),
            (
                "crates/jlreq/src/engine/layout/labels.rs",
                "label_options(state.options, format, labels, number_edge)?",
                "label_options(state.options, format, labels, labels.positions.1)?",
            ),
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "self.head = None;",
                "self.number = None;",
            ),
            (
                "crates/jlreq-core/src/region/grid/labels.rs",
                "self.number = None;",
                "self.head = None;",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "hideHead hideNumber foot (first + 1) rest",
                "hideHead hideNumber foot first rest",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "if page ∈ hideNumber then none",
                "if page ∈ foot then none",
            ),
        ]);
    }

    #[test]
    fn duplicate_label_pages_and_missing_running_heads_reach_the_page_reader() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production page labels");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("page labels").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        for (guard, flipped, term, changed) in [
            (
                "if !pages.insert(page)",
                "if pages.insert(page)",
                "def rustRepeatedPage (fresh : Bool) : Bool := !fresh",
                "def rustRepeatedPage (fresh : Bool) : Bool := fresh",
            ),
            (
                "&& (copy.even.is_some() || number.is_none())",
                "&& (copy.even.is_some() && number.is_none())",
                "  !odd && (even || !number)",
                "  !odd && (even && !number)",
            ),
        ] {
            assert_eq!(source.matches(guard).count(), 1, "{guard}");
            tree.texts
                .insert(file.to_owned(), source.replace(guard, flipped));
            tree.texts.insert(model.to_owned(), terms.clone());
            assert!(super::wire::check(&tree, &list).is_err(), "{flipped}");
            assert_eq!(terms.matches(term).count(), 1, "{term}");
            tree.texts
                .insert(model.to_owned(), terms.replace(term, changed));
            super::wire::check(&tree, &list).expect("the changed guard must reach Lean");
        }
    }

    #[test]
    fn requested_labels_keep_their_distinct_pages_fields_and_head_requirements() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "let odd = labels.get(\"odd_head\").map(running_head)",
                        "let odd = labels.get(\"even_head\").map(running_head)",
                    ),
                    (
                        "labels.get(\"page_number\").map(label_size)",
                        "labels.get(\"number\").map(label_size)",
                    ),
                    (
                        "let text = non_empty_string(head.get(\"text\"), \"running head\")?",
                        "let text = string(head.get(\"text\"), \"running head\")?",
                    ),
                    (
                        "\"bottom-center\") => Ok(LabelPosition::BottomCenter)",
                        "\"bottom-center\") => Ok(LabelPosition::TopCenter)",
                    ),
                    (
                        ".map(|v| non_negative_i32(Some(v), \"gap\"))",
                        ".map(|v| positive_i32(Some(v), \"gap\"))",
                    ),
                    ("\"one-and-half\" => true,", "\"one-and-half\" => false,"),
                    ("\"overlap\" => true,", "\"overlap\" => false,"),
                    (
                        ".and_then(|page| page.get(\"labels\"))",
                        ".and_then(|page| page.get(\"label\"))",
                    ),
                    ("copy.odd.is_none()", "copy.odd.is_some()"),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "    (\"page_number\",savedSize reader),",
                        "    (\"page_number\",savedSize .rust),",
                    ),
                    (
                        "    (\"pair_spacing\",savedChoice [\"double\",\"one-and-half\"]),",
                        "    (\"pair_spacing\",savedChoice [\"double\"]),",
                    ),
                    (
                        "    (\"number_clearance\",savedChoice [\"adjacent\",\"overlap\"]),",
                        "    (\"number_clearance\",savedChoice [\"overlap\"]),",
                    ),
                    (
                        "    (\"omit_heads_on\",pageNumbers reader),",
                        "    (\"omit_heads_on\",savedArray),",
                    ),
                    (
                        "    (\"bottom_center_numbers_on\",pageNumbers reader)]",
                        "    (\"bottom_center_numbers_on\",savedArray)]",
                    ),
                    (
                        "    | .rust => !rustMissingHead odd even number",
                        "    | .rust => !rustMissingHead even odd number",
                    ),
                    (
                        "    | .rust => !rustRepeatedPage (!seen.contains n)",
                        "    | .rust => !rustRepeatedPage (seen.contains n)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn label_selectors_use_valid_and_distinct_physical_pages() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                ("if !pages.insert(page)", "if pages.insert(page)"),
                (
                    "let n = positive_i32(Some(item), \"physical page\")?;",
                    "let n = non_negative_i32(Some(item), \"physical page\")?;",
                ),
                (
                    "label_pages(labels.get(\"omit_heads_on\"))?",
                    "label_pages(labels.get(\"omit_numbers_on\"))?",
                ),
                (
                    "label_pages(labels.get(\"bottom_center_numbers_on\"))?",
                    "label_pages(None)?",
                ),
            ],
        )]);
    }

    #[test]
    fn page_selection_checks_each_list_and_preserves_global_omissions() {
        grid_rejects(&[
            (
                "crates/jlreq/src/pages.rs",
                "self.hidden_heads.binary_search(&page).is_ok()",
                "self.hidden_heads.binary_search(&page).is_err()",
            ),
            (
                "crates/jlreq/src/pages.rs",
                "self.hidden_numbers.binary_search(&page).is_err()",
                "self.hidden_numbers.binary_search(&page).is_ok()",
            ),
            (
                "crates/jlreq/src/pages.rs",
                "self.centered_numbers.binary_search(&page).is_ok()",
                "self.centered_numbers.binary_search(&page).is_err()",
            ),
            (
                "crates/jlreq/src/pages.rs",
                "leaves.first() == Some(&0)",
                "false",
            ),
            (
                "crates/jlreq/src/pages.rs",
                "!leaves.is_sorted_by(|a, b| a < b)",
                "!leaves.is_sorted_by(|a, b| a <= b)",
            ),
            (
                "crates/jlreq/src/pages.rs",
                "self.show_numbers && self.hidden_numbers",
                "self.show_numbers || self.hidden_numbers",
            ),
        ]);
    }

    const DIAGNOSTIC_CHANGES: &[(&str, &[(&str, &str)])] = &[
        (
            "crates/jlreq-conformance/src/sample_engine.rs",
            &[
                (
                    "\"line {line}: input is not UTF-8\"",
                    "\"input is not UTF-8\"",
                ),
                (
                    "Self::Message(message) => formatter.write_str(message)",
                    "Self::Message(_) => formatter.write_str(\"invalid JSON\")",
                ),
                (
                    "Self::Read(error) => fmt::Display::fmt(error, formatter)",
                    "Self::Read(error) => fmt::Debug::fmt(error, formatter)",
                ),
                (
                    "Self::Request(error) => fmt::Display::fmt(error, formatter)",
                    "Self::Request(error) => fmt::Debug::fmt(error, formatter)",
                ),
                (
                    "Self::Validation(error) => fmt::Display::fmt(error, formatter)",
                    "Self::Validation(error) => fmt::Debug::fmt(error, formatter)",
                ),
                (
                    "Self::Message(message.to_owned())",
                    "Self::Message(message.trim().to_owned())",
                ),
                (
                    "Self::Message(message)\n    }",
                    "Self::Message(message.to_lowercase())\n    }",
                ),
                (
                    "Self::Read(error)\n    }",
                    "Self::Message(error.to_string().to_uppercase())\n    }",
                ),
                (
                    "Self::Request(error)\n    }",
                    "Self::Message(error.to_string().to_uppercase())\n    }",
                ),
                (
                    "Self::Validation(error)\n    }",
                    "Self::Message(error.to_string().to_uppercase())\n    }",
                ),
                (
                    "#[path = \"sample_engine/protocol.rs\"]",
                    "#[path = \"alternate/protocol.rs\"]",
                ),
                (
                    "io::{self, BufRead, Write}",
                    "io::{self, BufRead, Read as Write}",
                ),
            ],
        ),
        (
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "formatter.write_str(&self.detail)",
                    "formatter.write_str(\"validation\")",
                ),
                ("detail: message,", "detail: message.trim().to_owned(),"),
                (
                    "Self::from(message.to_owned())",
                    "Self::from(String::new())",
                ),
            ],
        ),
        (
            "crates/jlreq-conformance/src/sample_engine/protocol.rs",
            &[
                (
                    "formatter.write_str(&self.0)",
                    "formatter.write_str(\"request\")",
                ),
                ("Self(message.to_owned())", "Self(message.to_lowercase())"),
                (
                    "Self(message)\n    }",
                    "Self(message.trim().to_owned())\n    }",
                ),
            ],
        ),
        (
            "crates/jlreq-conformance/src/transport.rs",
            &[
                (
                    "formatter.write_str(&self.0)",
                    "formatter.write_str(\"bytes\")",
                ),
                (
                    "Self(message)\n    }",
                    "Self(message.to_lowercase())\n    }",
                ),
            ],
        ),
    ];

    #[test]
    fn diagnostics_follow_the_active_error_conversions() {
        wire_rejects(DIAGNOSTIC_CHANGES);
    }

    const READER_REWRITES: &[(&str, &[(&str, &str)])] = &[(
        "proofs/lean/Jlreq/Wire.lean",
        &[
            (
                "else if 200000 - s.messages + 1 ≤ 200000 then printReply answer s chars",
                "else if 200000 - s.messages + 1 < 200000 then printReply answer s chars",
            ),
            (
                "deliverParts (rustRecord answer) ⟨268435456",
                "deliverParts (rustRecord answer) ⟨268435455",
            ),
            (
                "if lf then respond charged else charged",
                "if lf then charged else respond charged",
            ),
            (
                "let last := if s.error.isSome || s.bytes.isEmpty then s else respond s",
                "let last := if s.bytes.isEmpty then s else respond s",
            ),
            (
                "(buffer.next bytes false).payload",
                "(buffer.next bytes true).payload",
            ),
            (
                "if b = 10 then ([], true) :: recordParts rest",
                "if b = 13 then ([], true) :: recordParts rest",
            ),
            (
                "(json.toUTF8.data.toList ++ [10])",
                "(json.toUTF8.data.toList ++ [13])",
            ),
            ("s.messages - code.charge", "s.messages + code.charge"),
            (
                "deliverParts (haskellRecord answer) ⟨268435456",
                "deliverParts (haskellRecord answer) ⟨268435455",
            ),
            (
                "byteMessages ocamlLoop (ocamlRecord answer)",
                "byteMessages racketLoop (ocamlRecord answer)",
            ),
            (
                "byteMessages racketLoop (racketRecord answer)",
                "byteMessages racketLoop (ocamlRecord answer)",
            ),
            (
                "then respond { s with stream := s.stream + 1 }",
                "then respond { s with stream := s.stream + 2 }",
            ),
            (
                "if alphabet.contains c then skipChars",
                "if !alphabet.contains c then skipChars",
            ),
            ("then some (10 + (c - 97))", "then some (11 + (c - 97))"),
            (
                "scanDigits (acc * 16 + digit) rest",
                "scanDigits (acc * 15 + digit) rest",
            ),
            ("scanDigits 0 (input.take 4)", "scanDigits 0 (input.take 3)"),
        ],
    )];

    #[test]
    fn native_reader_models_retain_their_calls_and_constants() {
        wire_rejects(READER_REWRITES);
    }

    #[test]
    fn line_placement_preserves_the_accepted_jidori_runs() {
        let source = "crates/jlreq-core/src/pipeline/composition.rs";
        grid_rejects(&[
            (source, "runs: &jidori,", "runs: &[],"),
            (
                source,
                "runs: &jidori,",
                "runs: &super::jidori::plan_line(paragraph, style, context)?.runs,",
            ),
        ]);
    }

    #[test]
    fn page_reference_marks_use_the_final_base_edge_and_protect_the_line_start() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "if paragraph.on_grid && matches!(kind, OrnamentKind::Reference)",
                "if paragraph.on_grid || matches!(kind, OrnamentKind::Reference)",
            ),
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "end.retreated_by(annotation_extent)",
                "start.retreated_by(annotation_extent)",
            ),
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "end.retreated_by(annotation_extent).max(WideOffset::zero())",
                "end.retreated_by(annotation_extent).min(WideOffset::zero())",
            ),
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "kind: OrnamentKind::Reference,",
                "kind: OrnamentKind::Script(crate::construct::ScriptPosition::Subscript),",
            ),
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "end.max(placement_inline_end(placement, placement_start))",
                "end.min(placement_inline_end(placement, placement_start))",
            ),
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "frame.place_construct(settings, ordinal, attachment.structure())?;",
                "drop(attachment);",
            ),
            (
                "crates/jlreq-core/src/pipeline/composition.rs",
                "let exact_block_extent = place_attachments(",
                "let exact_block_extent = skip_marks(",
            ),
        ]);
    }

    #[test]
    fn page_reference_calls_pass_the_last_base_edge() {
        grid_rejects(&[(
            "crates/jlreq-core/src/pipeline/placement.rs",
            "mark_origin(end, annotation_extent)",
            "mark_origin(start, annotation_extent)",
        )]);
    }

    #[test]
    fn page_marks_keep_both_script_bands_outside_the_body() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "before: annotation,",
                "before: mirrored,",
            ),
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "reserved: body,",
                "reserved: full.narrow(),",
            ),
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "self.mirrored_extent = self.mirrored_extent.max(placed);",
                "self.mirrored_extent = self.mirrored_extent.min(placed);",
            ),
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "self.attachment_extent = self.attachment_extent.max(placed);",
                "self.attachment_extent = self.attachment_extent.min(placed);",
            ),
            (
                "crates/jlreq-core/src/pipeline/placement.rs",
                "if run.kind.mirrored() {",
                "if !run.kind.mirrored() {",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "(annotation, body, body + annotation + mirrored)",
                "(annotation, body + mirrored, body + annotation + mirrored)",
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                "self.interlinear = before;",
                "self.interlinear = BlockExtent::zero();",
            ),
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                ".with_interlinear(position.interlinear_before());",
                ".with_interlinear(BlockExtent::zero());",
            ),
        ]);
    }

    #[test]
    fn page_rows_expose_only_nonzero_interlinear_space() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "let before = position.interlinear_before();",
                "let before = BlockExtent::zero();",
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "if before.is_positive() {",
                "if !before.is_positive() {",
            ),
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                "fields.insert(\"interlinear_before\".to_owned(), Value::from(before.units()));",
                "fields.insert(\"interlinear_before\".to_owned(), Value::from(1));",
            ),
        ]);
    }

    #[test]
    fn wire_rows_check_the_optional_positive_interlinear_space() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "positive_i32(Some(before), \"interlinear_before\")?;",
                    "non_negative_i32(Some(before), \"interlinear_before\")?;",
                ),
                (
                    "if let Some(before) = row.get(\"interlinear_before\") {",
                    "if let Some(before) = row.get(\"interlinear\") {",
                ),
                (
                    "\"measure\",\n                    \"interlinear_before\",",
                    "\"measure\",",
                ),
            ],
        )]);
    }

    #[test]
    fn page_interlinear_coordinates_preserve_body_positions() {
        grid_rejects(&[
            (
                "crates/jlreq/src/result/page_geometry.rs",
                "position.interlinear_before()",
                "jlreq_core::BlockExtent::zero()",
            ),
            (
                "crates/jlreq/src/result/page_geometry.rs",
                "edge.checked_add(distance)",
                "edge.checked_sub(distance)",
            ),
            (
                "crates/jlreq/src/result/page_geometry.rs",
                "edge.checked_sub(distance)",
                "edge.checked_add(distance)",
            ),
            (
                "crates/jlreq/src/result/page_geometry.rs",
                "interlinear(y, before, false)",
                "interlinear(y, before, true)",
            ),
            (
                "crates/jlreq/src/result/page_geometry.rs",
                "interlinear(x, before, true)",
                "interlinear(x, before, false)",
            ),
            (
                "crates/jlreq/src/engine/layout/labels.rs",
                "jlreq_core::BlockExtent::zero()",
                "label.line.block_extent",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "(slot.1 + before, slot.2)",
                "(slot.1 - before, slot.2)",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "(slot.1, slot.2 - before)",
                "(slot.1, slot.2 + before)",
            ),
        ]);
    }

    #[test]
    fn a_rounded_endnote_can_meet_the_column_edge_in_both_sources() {
        grid_rejects(&[
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "lower + cell ≤ span then lower + cell",
                "lower + cell < span then lower + cell",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "size <= grid.line_extent()",
                "size < grid.line_extent()",
            ),
        ]);
    }

    #[test]
    fn endnote_rows_preserve_the_edge_and_the_selected_indent() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "if count <= 0_i32",
                "if count < 0_i32",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "self.single = true",
                "self.single = false",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "grid.line_gap().half_rounded_up()",
                "grid.line_gap()",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                ".checked_sub(body)?.checked_sub(body)?",
                ".checked_sub(body)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "if available < cell",
                "if available > cell",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "if spare > cell.checked_sub(spare)?",
                "if spare >= cell.checked_sub(spare)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "if length > grid.line_extent()",
                "if length >= grid.line_extent()",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "if !self.single",
                "if self.single",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "grid.line_extent().checked_sub(length)?",
                "grid.line_extent()",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "let target := span - body - body\n  if target",
                "let target := span - body\n  if target",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "if spare > cell - spare",
                "if spare >= cell - spare",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "if single then cell else cell + cell) else 0\n  if cell",
                "if single then cell else cell) else 0\n  if cell",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "span < first ∨ first ≤ extra then",
                "span < first ∨ first < extra then",
            ),
        ]);
    }

    #[test]
    fn endnote_fragments_follow_the_column_and_keep_the_body_gap() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "self.endnotes.insert(index, note).is_some()",
                "self.endnotes.insert(index, note).is_none()",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "if !previous.is_positive()",
                "if previous.is_positive()",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                ".checked_add(note.line_gap(self.grid))?",
                ".checked_add(BlockExtent::zero())?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "self.fit(at, total)?",
                "self.fit(at, depth)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "measure.checked_add(inset)? > available",
                "measure.checked_add(inset)? >= available",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "at.used.checked_add(count)? == self.grid.lines_per_column()",
                "at.used.checked_add(count)? < self.grid.lines_per_column()",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "room.checked_sub(total)?",
                "room",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "rows.chunk_by(|a, b| a.0 == b.0)",
                "rows.chunk_by(|a, b| a.0 != b.0)",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "cursor.inset_line(start, depth, inset)?",
                "cursor.inset_line(start, depth, InlineExtent::zero())?",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "if last then (free, 0) else (0, free)",
                "if last then (0, free) else (free, 0)",
            ),
            (
                "proofs/lean/Jlreq/PageGrid.lean",
                "span em (coveringLines total em gap) gap - total",
                "span em (coveringLines total em gap) gap",
            ),
        ]);
    }

    #[test]
    fn column_measure_uses_the_active_bands() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                "self.column_measure().fit(at, depth)",
                "self.column_measure().fit(at, block_extent(self.grid.em()))",
            ),
            (
                "crates/jlreq-core/src/region/page_plan/endnote.rs",
                "self.column_measure().endnote_space(note, band, row)?",
                "self.column_measure().endnote_space(Endnote::new(), band, row)?",
            ),
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                "bands: &self.bands,",
                "bands: &[],",
            ),
            (
                "crates/jlreq-core/src/region/page_plan.rs",
                "measure = measure.min(band.measure)",
                "measure = measure.max(band.measure)",
            ),
        ]);
    }

    #[test]
    fn page_headings_use_the_measured_line_depth() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/cursor.rs",
                "position.line_depth = size;",
                "position.line_depth = block_extent(self.grid.em);",
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                "line_depth: block_extent(self.em),",
                "line_depth: self.line_gap,",
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                "position.line_depth = depth;",
                "position.line_depth = self.line_gap;",
            ),
            (
                "crates/jlreq/src/result/page_geometry.rs",
                "crate::units::raw_block_extent(position.line_depth())",
                "crate::units::raw_block_extent(position.interlinear_before())",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "plan.apply_block(state.document, named, format.grid)?;",
                "plan.use_initial_cell(state.document);",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "self.cell = size;",
                "self.cell = self.cell;",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "|| block.inline_heading().is_some()",
                "&& block.inline_heading().is_some()",
            ),
        ]);
    }

    #[test]
    fn heading_leading_consumes_every_remaining_line() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/cursor.rs",
                "rest = tail;",
                "rest = &[];",
            ),
            (
                "crates/jlreq-core/src/region/grid/cursor.rs",
                "free = free.checked_sub(grid.line_gap)?.checked_sub(*line)?;",
                "free = free.checked_sub(*line)?;",
            ),
        ]);
    }

    #[test]
    fn endnotes_bind_their_format_and_earlier_body_mark() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "1 => format.indent = Some(Indent::One)",
                    "1 => format.indent = Some(Indent::Two)",
                ),
                (
                    "format.first_line = Some(cells)",
                    "format.first_line = Some(1)",
                ),
                (
                    "let mark = read_anchor(required(block, \"anchor\")?)?;",
                    "let mark = (\"p\",0);",
                ),
                ("block.endnote.is_none()", "block.endnote.is_some()"),
                ("if !marks.contains(&mark)", "if marks.contains(&mark)"),
                ("if endnote.is_some() {", "if endnote.is_none() {"),
                (
                    "NoteChannel::End => &self.endnote,",
                    "NoteChannel::End => &self.last,",
                ),
                (
                    "self.verify_link(&part, (start, previous), NoteChannel::End)?;",
                    "self.verify_link(&part, (0, previous), NoteChannel::End)?;",
                ),
                (
                    "notes.endnote.is_some_and(|part| part.next.is_some())",
                    "notes.endnote.is_some_and(|part| part.next.is_none())",
                ),
                (
                    "row.get(\"footnote\").is_some()\n            || row.get(\"sidenote\").is_some()\n            || row.get(\"endnote\").is_some()",
                    "row.get(\"footnote\").is_some()\n            || row.get(\"sidenote\").is_some()\n            && row.get(\"endnote\").is_some()",
                ),
                (
                    "return self.unruled_note(row, (id, at), false);",
                    "return self.unruled_note(row, (\"n\", at), false);",
                ),
                (
                    "positive_i32(row.get(\"measure\"), \"note measure\")?",
                    "non_negative_i32(row.get(\"measure\"), \"note measure\")?",
                ),
            ],
        )]);
    }

    #[test]
    fn endnotes_keep_their_locations_and_both_links() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "return plan.with_endnote(index, note);",
                "return plan.with_endnote(0, note);",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "address(index.checked_sub(1).and_then(|i| positions.get(i)), current)",
                "address(index.checked_add(1).and_then(|i| positions.get(i)), current)",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "\"anchor\":{\"block_id\":target,\"offset\":offset},\"previous\":previous,\"next\":next",
                "\"anchor\":{\"block_id\":target,\"offset\":offset},\"previous\":next,\"next\":previous",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "if block.endnote.is_some()",
                "if block.endnote.is_none()",
            ),
        ]);
    }

    #[test]
    fn endnote_marks_come_from_the_earlier_body() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "if entry.2.isSome then [] else bodyMarks [entry.1]",
                    "if entry.2.isSome then bodyMarks [entry.1] else []",
                ),
                (
                    "(item.2.all fun hit => decide (hit ∈ seen))",
                    "(item.2.all fun hit => decide (hit ∉ seen))",
                ),
                (
                    "endnoteTargets (seen ++ markBlock item) tail",
                    "endnoteTargets seen tail",
                ),
            ],
        )]);
    }

    #[test]
    fn replay_checks_endnote_targets_and_exclusive_fields() {
        wire_rejects(&[
            (
                "crates/jlreq/src/replay.rs",
                &[
                    (
                        "if let Some(note) = block.endnote() {",
                        "if let Some(note) = block.endnote().filter(|_|false) {",
                    ),
                    (
                        "note.format.continuation_indent() == 1_i32",
                        "note.format.continuation_indent() == 2_i32",
                    ),
                    ("note.format.requested_line_gap()", "None"),
                    (
                        ".get(Key::Offset)\n        .ok_or_else(|| malformed(\"an endnote requires an offset\"))?",
                        ".get(Key::Offset).unwrap_or(\"0\")",
                    ),
                    (
                        "Some(\"1\") => note = note.with_single_cell_indent(),",
                        "Some(\"1\") => {},",
                    ),
                    ("Key::Target,\n            Key::Gap,", "Key::Gap,"),
                    (
                        "if fields.get(BlockField::FirstLine).is_some()",
                        "if fields.get(BlockField::FirstLine).is_none()",
                    ),
                    (
                        "note.with_first_line_characters(number(n)?)?",
                        "note.with_first_line_characters(1)?",
                    ),
                    (
                        "note.gap(crate::units::block_extent(number(n)?))?",
                        "note.gap(crate::units::block_extent(0))?",
                    ),
                ],
            ),
            (
                "crates/jlreq/src/document.rs",
                &[
                    ("target >= block.range.start", "target < block.range.start"),
                    ("refs.validate_notes(&self.blocks)?;", ""),
                    ("&& boundaries.binary_search(byte).is_ok()", ""),
                    (
                        ".all(|b| b.note_anchor().is_none())",
                        ".all(|b| b.footnote().is_none())",
                    ),
                    ("role: BlockRole::Endnote(note),", "role: BlockRole::Body,"),
                ],
            ),
            (
                "crates/jlreq/src/pages.rs",
                &[
                    ("self.format = self.format.with_single_cell_indent();", ""),
                    (
                        "self.format.with_first_line_characters(count)?",
                        "self.format.with_first_line_characters(1)?",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn endnote_rows_belong_to_the_measured_block() {
        grid_rejects(&[
            (
                "crates/jlreq/src/engine/preparation.rs",
                ".filter_map(crate::DocumentBlock::note_anchor)",
                ".filter_map(crate::DocumentBlock::footnote)",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "pages = reserve_block(pages, measured.len(), named)?;",
                "pages = reserve_block(pages, index, named)?;",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "pages.with_endnote(index, note.format)?",
                "pages.with_endnote(0, note.format)?",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                ".and_then(crate::DocumentBlock::endnote)",
                ".and_then(crate::DocumentBlock::footnote)",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "placed.add((rows, endnote), &result, &mut notes)?",
                "placed.add((rows, None), &result, &mut notes)?",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "endnotes: self.endnotes,",
                "endnotes: Vec::new(),",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "endnote.map_or(Source::Body, Source::Endnote)",
                "Source::Body",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "&mut state.endnotes,\n                    ends.entry(id).or_default()",
                "&mut state.endnotes,\n                    ends.entry(0).or_default()",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "&mut state.endnotes,",
                "&mut state.footnotes,",
            ),
        ]);
    }

    #[test]
    fn parallel_note_paragraphs_follow_their_body_clusters_through_layout_and_replay() {
        let document = "crates/jlreq/src/document.rs";
        let records = "crates/jlreq/src/replay.rs";
        let engine = "crates/jlreq/src/engine/layout.rs";
        let rows = "crates/jlreq/src/engine/layout/footnotes.rs";
        grid_rejects(&[
            (
                document,
                "role: BlockRole::Parallel(anchor)",
                "role: BlockRole::Footnote(anchor)",
            ),
            (
                document,
                ".or_else(|| self.parallel_note())",
                ".or_else(|| self.footnote())",
            ),
            (
                records,
                "Parallel => \"parallel-of\"",
                "Parallel => \"sidenote-of\"",
            ),
            (
                records,
                "BlockField::Parallel, anchor.block_id()",
                "BlockField::Parallel, block.id()",
            ),
            (
                records,
                "Ok(BlockRole::Parallel(",
                "Ok(BlockRole::Footnote(",
            ),
            (engine, "placed.parallel(", "placed.skip_parallel("),
            (
                engine,
                "block.and_then(crate::DocumentBlock::parallel_note)",
                "block.and_then(crate::DocumentBlock::sidenote)",
            ),
            (
                engine,
                "parallel_notes: self.parallel_notes",
                "parallel_notes: self.endnotes",
            ),
            (rows, "Source::Parallel(id) =>", "Source::Endnote(id) =>"),
            (rows, "&mut state.parallel_notes", "&mut state.footnotes"),
        ]);
    }

    #[test]
    fn parallel_reference_bounds_and_note_gaps_reach_the_grid() {
        let note = "crates/jlreq/src/engine/layout/footnotes/parallel.rs";
        grid_rejects(&[
            (
                note,
                "start, line.block_extent_26_6()",
                "start, area.line_gap()",
            ),
            (note, "if area.uses_spread()", "if !area.uses_spread()"),
            (
                note,
                "grid.place_parallel_notes(&lines)?",
                "grid.place_vertical_parallel_notes_by_spread(&lines)?",
            ),
            (note, "area.note_gap()", "area.line_gap()"),
            (
                note,
                ".sort_by_key(|entry| entry.0)",
                ".sort_by_key(|entry| entry.1)",
            ),
            (note, "range.end <= byte", "range.end < byte"),
            (
                note,
                "grid.parallel_target(mark)",
                "grid.parallel_target(earlier)",
            ),
            (
                note,
                "note.font_size = cell;",
                "note.font_size = options.font_size;",
            ),
            (
                note,
                "note.first_line_indent = 0_i32;",
                "note.first_line_indent = 1;",
            ),
            (
                MODEL,
                "start ≤ byte ∧ byte < stop",
                "start ≤ byte ∧ byte ≤ stop",
            ),
            (
                MODEL,
                "if first then (some offset, between)",
                "if first then (some offset, lineGap)",
            ),
            (
                MODEL,
                "if perSpread then paired else single",
                "if perSpread then single else paired",
            ),
        ]);
    }

    #[test]
    fn the_facade_uses_each_registration_to_recover_the_page_source() {
        let layout = "crates/jlreq/src/engine/layout.rs";
        let images = "crates/jlreq/src/document/illustrations.rs";
        grid_rejects(&[
            (layout, ".get(fragment.index)", ".get(0)"),
            (images, "wrapped.get(image.index)?", "wrapped.get(0)?"),
            (images, "relative.get(image.index)?", "relative.get(0)?"),
        ]);
    }

    #[test]
    fn wire_rows_preserve_the_registration_and_placement_of_each_item() {
        let wire = "crates/jlreq-conformance/src/footnotes.rs";
        grid_rejects(&[
            (wire, ".get(note.index)", ".get(0)"),
            (wire, "a.index == b.index", "a.index != b.index"),
            (wire, "later.item.position()", "part.position()"),
            (
                wire,
                "image.item.rule)?",
                "jlreq_core::IllustrationPosition::ColumnFoot)?",
            ),
            (wire, "image.item.position,", "*position,"),
        ]);
    }

    #[test]
    fn page_inputs_keep_the_name_of_each_count_and_gap() {
        let layout = "crates/jlreq/src/engine/layout.rs";
        let replay = "crates/jlreq/src/replay.rs";
        let notes = "crates/jlreq/src/replay/parallel.rs";
        grid_rejects(&[
            (
                layout,
                "with_orphan(format.orphan()",
                "with_orphan(format.widow()",
            ),
            (
                layout,
                "with_widow(format.widow()",
                "with_widow(format.orphan()",
            ),
            (
                replay,
                "OrphanLines, format.orphan()",
                "OrphanLines, format.widow()",
            ),
            (
                replay,
                "WidowLines, format.widow()",
                "WidowLines, format.orphan()",
            ),
            (replay, "with_orphan(minimum", "with_widow(minimum"),
            (replay, "with_widow(minimum", "with_orphan(minimum"),
            (
                notes,
                "ParallelNoteGap)?.unwrap_or(line)",
                "ParallelNoteGap)?.unwrap_or_default()",
            ),
        ]);
    }

    #[test]
    fn saved_parallel_areas_retain_units_edges_and_spread_selection() {
        let area = "crates/jlreq-core/src/region/grid/parallel/area.rs";
        let page = "crates/jlreq/src/pages/parallel.rs";
        let options = "crates/jlreq/src/options.rs";
        let replay = "crates/jlreq/src/replay.rs";
        let saved = "crates/jlreq/src/replay/parallel.rs";
        grid_rejects(&[
            (area, "Self::Head => \"head\"", "Self::Head => \"foot\""),
            (
                area,
                "Self::ForeEdge => \"fore-edge\"",
                "Self::ForeEdge => \"right\"",
            ),
            (page, ".div_euclid(self.core.cell())", ".div_euclid(1)"),
            (
                page,
                "self.grid.with_parallel_area(area.core)?",
                "self.grid",
            ),
            (page, "self.checked()", "Ok(self)"),
            (
                options,
                "options.writing_mode = area.writing_mode();",
                "options.writing_mode = WritingMode::HorizontalTb;",
            ),
            (
                options,
                "area.writing_mode() != self.writing_mode",
                "area.writing_mode() == self.writing_mode",
            ),
            (replay, "parallel::write(out, area);", ""),
            (replay, "parallel::present(fields)", "false"),
            (replay, "parallel::read(fields, grid)?", "grid"),
            (
                replay,
                "ParallelCharacters => \"parallel-characters\"",
                "ParallelCharacters => \"note-length\"",
            ),
            (
                saved,
                "Some(\"spread\") => area.by_spread()?",
                "Some(\"spread\") => area",
            ),
            (
                saved,
                "raw_block_extent(core.note_gap())",
                "raw_block_extent(core.line_gap())",
            ),
            (
                saved,
                "Key::ParallelCell, core.cell()",
                "Key::ParallelCell, 1",
            ),
            (
                saved,
                "if let Some(gap) = fields.get(Key::ParallelClearance)",
                "if let Some(gap) = fields.get(Key::ParallelNoteGap)",
            ),
            (MODEL, "measure / noteCell", "measure / (noteCell + 1)"),
            (MODEL, "vertical == expected", "vertical != expected"),
        ]);
    }

    #[test]
    fn page_settings_and_replay_retain_the_rejected_option() {
        let page = "crates/jlreq/src/pages/parallel.rs";
        let saved = "crates/jlreq/src/replay/parallel.rs";
        let labels = "crates/jlreq/src/pages.rs";
        let image = "crates/jlreq/src/document/illustrations.rs";
        let replay = "crates/jlreq/src/replay.rs";
        grid_rejects(&[
            (page, "OptionKind::ParallelNoteGap", "OptionKind::LineGap"),
            (
                page,
                "OptionKind::ParallelClearance",
                "OptionKind::ColumnGap",
            ),
            (saved, "OptionKind::ParallelNoteGap", "OptionKind::LineGap"),
            (
                saved,
                "OptionKind::ParallelClearance",
                "OptionKind::ColumnGap",
            ),
            (labels, "OptionKind::LabelGap", "OptionKind::LineGap"),
            (replay, "OptionKind::LabelGap", "OptionKind::LineGap"),
            (
                image,
                "OptionKind::IllustrationInline",
                "OptionKind::IllustrationBlock",
            ),
            (
                image,
                "OptionKind::IllustrationBlock",
                "OptionKind::IllustrationInline",
            ),
            (image, "OptionKind::IllustrationGap", "OptionKind::TableGap"),
            (
                replay,
                "OptionKind::IllustrationInline",
                "OptionKind::IllustrationBlock",
            ),
            (
                replay,
                "OptionKind::IllustrationBlock",
                "OptionKind::IllustrationInline",
            ),
            (
                replay,
                "OptionKind::IllustrationGap",
                "OptionKind::TableGap",
            ),
        ]);
    }

    #[test]
    fn a_length_keeps_its_kind_in_options_notes_labels_and_replay() {
        let page = "crates/jlreq/src/pages/parallel.rs";
        let replay = "crates/jlreq/src/replay.rs";
        grid_rejects(&[
            (
                "crates/jlreq/src/options.rs",
                "LineExtent(format.measure), FontSize(format.em)",
                "LineExtent(format.em), FontSize(format.measure)",
            ),
            (
                "crates/jlreq/src/engine/layout/labels.rs",
                "LineExtent(measure), FontSize(labels.size)",
                "LineExtent(labels.size), FontSize(measure)",
            ),
            (page, "from_raw(core.cell())", "from_raw(1)"),
            (
                page,
                "font_size.0.raw(), characters",
                "characters, font_size.0.raw()",
            ),
            (
                "crates/jlreq/src/replay/parallel.rs",
                "FontSize(cell)",
                "grid.font_size()",
            ),
            (
                replay,
                "LineExtent(positive_units(extent, OptionKind::LineExtent)?)",
                "LineExtent(em.0)",
            ),
            (
                replay,
                "characters_per_line: number(chars)?,\n            lines_per_column: number(lines)?,",
                "characters_per_line: number(lines)?,\n            lines_per_column: number(chars)?,",
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                "let GridCounts {\n            characters_per_line: characters,\n            lines_per_column: lines,",
                "let GridCounts {\n            characters_per_line: lines,\n            lines_per_column: characters,",
            ),
        ]);
    }

    #[test]
    fn parallel_note_positions_share_the_block_extent_and_keep_the_reference_edge() {
        let band = "crates/jlreq-core/src/region/grid/parallel/area/placement.rs";
        grid_rejects(&[
            (
                band,
                "ParallelNoteEdge::ForeEdge => left",
                "ParallelNoteEdge::ForeEdge => !left",
            ),
            (
                band,
                "start.extent_to(far).checked_sub(depth)?",
                "start.extent_to(far).checked_add(depth)?",
            ),
            (
                band,
                "self.size.inline().checked_sub(area.line_extent())?",
                "self.size.inline().checked_sub(self.line_extent)?",
            ),
            (
                band,
                "self.parallel_edge(area.vertical(), offset, depth)?",
                "self.parallel_edge(false, offset, depth)?",
            ),
            (band, "if page == 0", "if page == 1"),
            (
                band,
                "self.parallel_edge(area.vertical(), across.narrow(), position.line_depth)",
                "self.parallel_edge(area.vertical(), across.narrow(), BlockExtent::zero())",
            ),
            (
                GRID,
                "body.checked_add(area.reservation(self.em)?)",
                "body.checked_sub(area.reservation(self.em)?)",
            ),
            (GRID, "area.leading(left)", "area.leading(!left)"),
            (
                GRID,
                "area.writing_mode() != mode",
                "area.writing_mode() == mode",
            ),
            (
                GRID,
                "self.body_origin(mode, (column, left), line)?",
                "self.body_origin(mode, (column, !left), line)?",
            ),
            (
                NOTES,
                "grid.column_origin(position.column, position.left)?",
                "grid.column_origin(position.column, !position.left)?",
            ),
            (
                CURSOR,
                ".column_origin(position.column, position.left)?",
                ".column_origin(position.column, !position.left)?",
            ),
            (
                FIGURE,
                ".column_origin(position.column, position.left)?",
                ".column_origin(position.column, !position.left)?",
            ),
            (
                ELEMENTS,
                ".column_origin(position.column(), position.is_left())?",
                ".column_origin(position.column(), !position.is_left())?",
            ),
            (MODEL, "head || (fore && left)", "head || (fore && !left)"),
            (
                MODEL,
                "limit - start - depth else start",
                "limit - start else start",
            ),
            (
                MODEL,
                "if before then (gap + measure, 0)",
                "if before then (gap, 0)",
            ),
        ]);
    }

    #[test]
    fn parallel_note_areas_preserve_the_measure_clearance_and_writing_mode() {
        let area = "crates/jlreq-core/src/region/grid/parallel/area.rs";
        grid_rejects(&[
            (
                area,
                ".grid_span(characters, InlineExtent::zero())",
                ".grid_span(1, InlineExtent::zero())",
            ),
            (area, "size.block().half_rounded_up()", "size.block()"),
            (area, "self.line_gap = gap;", "self.note_gap = gap;"),
            (area, "self.note_gap = gap;", "self.line_gap = gap;"),
            (area, "self.cell >= body", "self.cell > body"),
            (
                area,
                "body.checked_add(body)?",
                "body.checked_add(InlineExtent::zero())?",
            ),
            (
                area,
                "self.line_extent.checked_add(gap)",
                "self.line_extent.checked_sub(gap)",
            ),
            (
                area,
                "ParallelNoteEdge::Head | ParallelNoteEdge::Foot",
                "ParallelNoteEdge::Head | ParallelNoteEdge::ForeEdge",
            ),
            (area, "if !self.vertical() {", "if self.vertical() {"),
            (area, "if self.vertical() {", "if !self.vertical() {"),
            (
                MODEL,
                "if cell < body ∧ total ≤ limit",
                "if cell ≤ body ∧ total ≤ limit",
            ),
            (MODEL, "(noteCell + 1) / 2", "(noteCell + 2) / 2"),
            (MODEL, "clearance.getD (body + body)", "clearance.getD body"),
        ]);
    }

    #[test]
    fn vertical_parallel_notes_use_only_the_adjacent_leaf_and_preserve_every_line() {
        let lines = "crates/jlreq-core/src/region/grid/parallel.rs";
        grid_rejects(&[
            (lines, "next == 1", "next == 2"),
            (lines, "next.checked_sub(next % 2)?", "next.checked_sub(1)?"),
            (lines, "even.checked_add(1)?", "even.checked_add(2)?"),
            (lines, "source < page", "source > page"),
            (lines, ".checked_sub(following)", ".checked_sub(line.gap)"),
            (
                lines,
                "following = line.gap;",
                "following = BlockExtent::zero();",
            ),
            (
                lines,
                "local.min(front).max(required)",
                "local.min(front).min(required)",
            ),
            (lines, "line.page <= last", "line.page < last"),
            (lines, "front.checked_add(back)?", "front.checked_add(1)?"),
            (
                lines,
                "if packed || source < page",
                "if packed && source < page",
            ),
            (
                lines,
                ".spread(lines, (first, last), &mut rows)",
                ".spread(lines, (last, first), &mut rows)",
            ),
            (
                MODEL,
                "min localRows front) required",
                "min localRows front) 0",
            ),
            (MODEL, "next - next % 2", "next - 1"),
            (
                MODEL,
                "if packed || source < page then 0",
                "if packed || source > page then 0",
            ),
        ]);
    }

    #[test]
    fn parallel_notes_keep_the_reference_target_and_the_carried_prefix() {
        let lines = "crates/jlreq-core/src/region/grid/parallel.rs";
        grid_rejects(&[
            (GRID, "mod parallel;", "#[cfg(test)] mod parallel;"),
            (lines, "self.page == page", "self.page != page"),
            (lines, "line.depth > limit", "line.depth >= limit"),
            (lines, "line.page < previous", "line.page > previous"),
            (
                lines,
                "if first { BlockExtent::zero() } else { self.gap }",
                "if first { self.gap } else { BlockExtent::zero() }",
            ),
            (
                lines,
                "room.checked_sub(self.depth)?",
                "room.checked_sub(self.gap)?",
            ),
            (lines, "page.checked_add(1)", "page.checked_add(2)"),
            (lines, "first.page.max(", "first.page.min("),
            (
                lines,
                "target.max(lower).min(upper)",
                "target.min(lower).min(upper)",
            ),
            (
                lines,
                "packed.advanced_by(slack)",
                "packed.advanced_by(shift)",
            ),
            (lines, "packed.extent_to(*position)", "BlockExtent::zero()"),
            (
                MODEL,
                "min (max target (packed + shift)) (packed + slack)",
                "max (max target (packed + shift)) (packed + slack)",
            ),
            (
                MODEL,
                "if first then 0 else gap) + depth",
                "if first then gap else 0) + depth",
            ),
            (
                MODEL,
                "if source = page then target else 0",
                "if source = page then 0 else target",
            ),
        ]);
    }

    #[test]
    fn sidenote_ordinals_check_the_last_column_of_each_spread() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/grid.rs",
                "let index = ordinal.checked_div(count)?;",
                "let index = ordinal;",
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                "index.checked_add(index % 2)?",
                "index.checked_add(1)? ",
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                "odd.checked_mul(count)?",
                "odd.saturating_mul(count)",
            ),
            (
                "crates/jlreq-core/src/region/grid.rs",
                ".checked_add(count.checked_sub(1)?)",
                ".checked_add(count)",
            ),
        ]);
    }

    #[test]
    fn sidenote_lines_keep_their_depth_and_carry_at_column_edges() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/grid/footnotes.rs",
                "PagePoint::vertical(left, inline.advanced_by(inset))",
                "PagePoint::vertical(left, inline)",
            ),
            (
                "crates/jlreq-core/src/region/grid/footnotes.rs",
                "left.advanced_by(block_extent(1))",
                "left.advanced_by(block_extent(2))",
            ),
            (
                "crates/jlreq-core/src/region/grid/footnotes.rs",
                "rows.reverse();",
                "",
            ),
            (
                "crates/jlreq-core/src/region/grid/footnotes.rs",
                "position.line_depth = note.depth;",
                "",
            ),
            (
                RESERVATIONS,
                "(mode != WritingMode::HorizontalTb) != note.side",
                "(mode == WritingMode::HorizontalTb) != note.side",
            ),
            (
                RESERVATIONS,
                "while first.ordinal <= at.ordinal",
                "while first.ordinal < at.ordinal",
            ),
            (
                RESERVATIONS,
                "line.take(free, remaining.is_none())",
                "line.take(free, false)",
            ),
            (RESERVATIONS, "*carry = Some(first);", "*carry = None;"),
            (
                RESERVATIONS,
                "line.take(full, true)?",
                "line.take(full, false)?",
            ),
            (
                RESERVATIONS,
                "let at = group.first()?.ordinal;",
                "let at = 0;",
            ),
            (
                RESERVATIONS,
                "self.grid.left_notes(at, &lines, shift)?",
                "self.grid.bottom_notes(at, &lines)?",
            ),
        ]);
    }

    #[test]
    fn sidenote_overflow_keeps_the_last_body_and_the_break_in_order() {
        grid_rejects(&[
            (RESERVATIONS, "first.note >= stop", "first.note > stop"),
            (RESERVATIONS, "let Some(_) = pending else {", "if false {"),
            (
                RESERVATIONS,
                "self.side_overflow(at.ordinal)?",
                "at.ordinal.checked_add(1)?",
            ),
            (
                RESERVATIONS,
                "self.notes.partition_point(|n| n.mark.0 <= block)",
                "self.notes.len()",
            ),
            (
                RESERVATIONS,
                "at != initial && next == first",
                "at == initial && next == first",
            ),
            (
                RESERVATIONS,
                "first.ordinal = at.ordinal;",
                "first.ordinal = initial.ordinal;",
            ),
            (
                RESERVATIONS,
                "self.side_space(at, free)?",
                "BlockExtent::zero()",
            ),
            (
                RESERVATIONS,
                "cost.checked_add(self.break_cost(at, 0, remaining)?)?",
                "cost",
            ),
            (
                RESERVATIONS,
                "self.available(at, Some(remaining))?",
                "remaining",
            ),
            (
                "crates/jlreq-core/src/region/grid/footnotes.rs",
                "BlockOffset::zero().advanced_by(shift)",
                "BlockOffset::zero()",
            ),
        ]);
    }

    #[test]
    fn parallel_requests_require_the_reserved_measure_and_matching_cell() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "item.get(\"kind\").and_then(Value::as_str) == Some(\"parallel\")",
                        "false",
                    ),
                    ("cell != area.cell", "cell == area.cell"),
                    ("width.checked_sub(spare)", "width.checked_add(spare)"),
                    ("width.checked_rem(cell)", "cell.checked_rem(width)"),
                    ("if cell > width {", "if cell >= width {"),
                    (
                        "\"a parallel note requires a reserved area on the page\"",
                        "\"no area\"",
                    ),
                    (
                        "\"a parallel note must reference the start of a body cluster\"",
                        "\"missing\"",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "if kind == \"parallel\" then",
                        "if kind != \"parallel\" then",
                    ),
                    ("if width == band.cell then", "if width != band.cell then"),
                ],
            ),
        ]);
    }

    #[test]
    fn parallel_output_uses_the_reference_line_and_the_selected_spread() {
        let file = "crates/jlreq-conformance/src/footnotes.rs";
        grid_rejects(&[
            (file, "if mark.parallel {", "if !mark.parallel {"),
            (file, "grid.parallel_target(reference)", "None"),
            (file, "if area.uses_spread() {", "if !area.uses_spread() {"),
            (
                file,
                ".parallel_position(page, start, part.depth)",
                ".parallel_position(1, start, part.depth)",
            ),
            (
                file,
                "part.depth > grid.size().block()",
                "part.depth >= grid.size().block()",
            ),
            (file, "area.note_gap()", "area.line_gap()"),
            (
                file,
                ".find(|part| part.depth",
                ".find(|_| true).filter(|part| part.depth",
            ),
        ]);
    }

    #[test]
    fn sidenote_checks_both_the_page_direction_and_the_rule() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "side == (mode == \"vertical-rl\")",
                        "side != (mode == \"vertical-rl\")",
                    ),
                    (
                        "\"a sidenote requires a vertical page\"",
                        "\"a note requires a page\"",
                    ),
                    (
                        "item.get(\"kind\").and_then(Value::as_str) == Some(\"sidenote\")",
                        "true",
                    ),
                    ("previous != kind", "previous == kind"),
                    (
                        "x.checked_add(depth).ok_or(\"invalid sidenote position\")?",
                        "x",
                    ),
                    (
                        "x < top || x.checked_add(thickness).is_none()",
                        "x <= top && x.checked_add(thickness).is_none()",
                    ),
                    (
                        "let side = row.contains_key(\"sidenote\");",
                        "let side = false;",
                    ),
                    ("|| row.get(\"sidenote\").is_some()", "|| false"),
                    ("if note.side {", "if !note.side {"),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    ("if page != some side then", "if page == some side then"),
                    (
                        "left + depth ≤ rule ∧ rule + width ≤ limit)",
                        "left + depth < rule ∧ rule + width < limit)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn sidenote_rows_follow_the_vertical_plan() {
        grid_rejects(&[
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "plan.with_sidenote(first.anchor, first.note.byte, &sizes)",
                "plan.with_footnote(first.anchor, first.note.byte, &sizes)",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "layout.footnotes().iter().chain(layout.sidenotes())",
                "layout.footnotes().iter().chain(layout.footnotes())",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "if first.note.side {",
                "if !first.note.side {",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "let kind = if mark.side {",
                "let kind = if !mark.side {",
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                "let code = if note.note.side {",
                "let code = if !note.note.side {",
            ),
        ]);
    }

    #[test]
    fn sidenote_occupancy_survives_a_table_continuation() {
        grid_rejects(&[
            (
                "crates/jlreq-core/src/region/page_plan/tables.rs",
                "self.closed.push(self.after);",
                "self.closed.clear();",
            ),
            (
                RESERVATIONS,
                "slot.ordinal < first.ordinal",
                "slot.ordinal <= first.ordinal",
            ),
            (
                RESERVATIONS,
                ".filter(|slot| slot.ordinal == first.ordinal)",
                ".filter(|slot| slot.ordinal != first.ordinal)",
            ),
            (
                RESERVATIONS,
                ".map_or(0_i32, |slot| slot.used)",
                ".map_or(0_i32, |_| 0_i32)",
            ),
        ]);
    }

    #[test]
    fn sidenote_records_preserve_the_kind_and_offset() {
        wire_rejects(&[
            (
                "crates/jlreq/src/document.rs",
                &[
                    (
                        "role: BlockRole::Sidenote(anchor),",
                        "role: BlockRole::Footnote(anchor),",
                    ),
                    (
                        "self.sidenote().map(|anchor| (anchor, true))",
                        "self.sidenote().map(|anchor| (anchor, false))",
                    ),
                    (
                        "BlockRole::Sidenote(anchor) => Some(anchor)",
                        "BlockRole::Sidenote(_) => None",
                    ),
                ],
            ),
            (
                "crates/jlreq/src/replay.rs",
                &[
                    (
                        "Key::Sidenote,\n            Key::Parallel,",
                        "Key::Parallel,",
                    ),
                    (
                        "BlockField::Sidenote, anchor.block_id()",
                        "BlockField::Target, anchor.block_id()",
                    ),
                    (
                        "fields.get(BlockField::Sidenote),",
                        "fields.get(BlockField::Target),",
                    ),
                    (
                        "(None, None, None, Some(target), None, Some(offset)) => Ok(BlockRole::Sidenote(",
                        "(None, None, None, Some(target), None, Some(offset)) => Ok(BlockRole::Footnote(",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[(
                    "none, none, none, some target, some atByte => some (true,target,atByte)",
                    "none, none, none, some target, some atByte => some (false,target,atByte)",
                )],
            ),
        ]);
    }

    #[test]
    fn sidenote_layout_preserves_the_vertical_rule_and_fragment_list() {
        grid_rejects(&[
            (
                "crates/jlreq/src/engine/layout.rs",
                "block.and_then(crate::DocumentBlock::margin_note)",
                "block.and_then(crate::DocumentBlock::footnote)",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "if block.margin_note().is_some()",
                "if block.footnote().is_some()",
            ),
            (
                "crates/jlreq/src/engine/layout.rs",
                "sidenotes: self.sidenotes,",
                "sidenotes: Vec::new(),",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "line.block_extent_26_6()",
                "note.cell.block_extent()",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "plan.with_sidenote(index, note.anchor.offset(), &rows)?",
                "plan.with_footnote(index, note.anchor.offset(), &rows)?",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "layout.footnotes().iter().chain(layout.sidenotes())",
                "layout.footnotes().iter().chain(layout.footnotes())",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "Rect::from_fixed(x, y, 1, length)",
                "Rect::from_fixed(x, y, length, 1)",
            ),
            (
                "crates/jlreq/src/engine/layout/footnotes.rs",
                "&mut state.sidenotes",
                "&mut state.footnotes",
            ),
            (
                "crates/jlreq/src/result.rs",
                "&self.sidenotes",
                "&self.footnotes",
            ),
        ]);
    }

    #[test]
    fn json_diagnostics_keep_the_checked_message_and_gate_order() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "if seen.keys.any repeated then",
                    "if seen.keys.all repeated then",
                ),
                (
                    "decide (seen.depth ≤ code.limit)",
                    "decide (seen.depth < code.limit)",
                ),
                (
                    "match jsonTest seen code.first with",
                    "match jsonTest seen code.second with",
                ),
                ("if seen.outside then some", "if !seen.outside then some"),
                (
                    "decide (seen.depth ≤ 127)) seen.keys seen.outside",
                    "decide (seen.depth < 127)) seen.keys seen.outside",
                ),
            ],
        )]);
    }

    #[test]
    fn json_strings_check_the_escape_alphabet_and_pair_both_surrogates() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/strict_json.rs",
            &[
                ("0..4", "0..3"),
                ("ch.to_digit(16)", "ch.to_digit(17)"),
                ("'\\0'..='\\u{1f}'", "'\\0'..='\\u{1e}'"),
                ("'u' => self.unicode_escape()", "'u' => Ok('u')"),
                ("self.expect('u')?", "self.expect('U')?"),
                ("0xd800..=0xdbff", "0xd801..=0xdbff"),
                ("0xdc00..=0xdfff", "0xdc00..=0xdffe"),
                ("char::from_u32(unit)", "char::from_u32(0)"),
                ("(low & 0x3ff)", "(low & 0x1ff)"),
                (".checked_add(0x1_0000)", ".checked_add(0x2_0000)"),
                ("text.push(self.escape()?)", "text.push('X')"),
            ],
        )]);
    }

    #[test]
    fn rust_json_checks_read_the_depth_and_flags_from_the_parser() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("Rust sources");
        let mut errors = Vec::new();
        let mut list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("reader and model agree");
        let full = list.clone();
        list.retain(|entry| entry.name != "Jlreq.Wire.rust_json");
        assert!(
            super::wire::check(&tree, &list).is_err(),
            "unchecked Rust JSON order"
        );

        let file = "crates/jlreq-conformance/src/strict_json.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("JSON reader").to_owned();
        let spec = tree.text(model).expect("JSON model").to_owned();
        let keys = "    if reader.repeated {\n        return Err(JsonFault::Keys);\n    }";
        let ints = "    if reader.outside {\n        return Err(JsonFault::Integer);\n    }";
        let both = format!("{keys}\n{ints}");
        let swapped = format!("{ints}\n{keys}");
        let term = "def rustJson : JsonOrder :=\n  ⟨127, .keys, .integers⟩";
        assert_eq!(spec.matches(term).count(), 1);
        for (before, after, program) in [
            (
                "MAX_NESTING: u8 = 127",
                "MAX_NESTING: u8 = 126",
                "126, .keys, .integers",
            ),
            (both.as_str(), swapped.as_str(), "127, .integers, .keys"),
        ] {
            assert_eq!(source.matches(before).count(), 1);
            let altered = format!("def rustJson : JsonOrder :=\n  ⟨{program}⟩");
            tree.texts
                .insert(file.to_owned(), source.replace(before, after));
            assert!(super::wire::check(&tree, &full).is_err(), "stale model");
            tree.texts
                .insert(model.to_owned(), spec.replace(term, &altered));
            super::wire::check(&tree, &full).expect("translation follows the changed reader");
            tree.texts.insert(file.to_owned(), source.clone());
            assert!(super::wire::check(&tree, &full).is_err(), "stale reader");
            tree.texts.insert(model.to_owned(), spec.clone());
        }
        super::wire::check(&tree, &full).expect("restored");
    }

    #[test]
    #[ignore = "requires the pinned Lean verifier"]
    fn rust_json_rejects_a_different_depth_or_error_order_in_lean() {
        use crate::reader_proof::{Outcome, Reader};

        let root = workspace_root().expect("workspace");
        let scratch = crate::write::Scratch::empty("rust-json").expect("scratch");
        let project = scratch.path();
        crate::reference_tab_proof::reader_project(&root, project).expect("pinned verifier");
        let source =
            std::fs::read_to_string(root.join("crates/jlreq-conformance/src/strict_json.rs"))
                .expect("reader");
        let keys = "    if reader.repeated {\n        return Err(JsonFault::Keys);\n    }";
        let ints = "    if reader.outside {\n        return Err(JsonFault::Integer);\n    }";
        let reader = Reader::RustJson;
        let original = super::wire::json_report(&source).expect("Rust syntax");
        assert_eq!(original, "json\t127\t1\t2\n");
        reader
            .check(project, &original, Outcome::Accepted)
            .expect("reader proof");
        for (changed, expected) in [
            (
                source.replace("MAX_NESTING: u8 = 127", "MAX_NESTING: u8 = 126"),
                "json\t126\t1\t2\n",
            ),
            (
                source.replace(&format!("{keys}\n{ints}"), &format!("{ints}\n{keys}")),
                "json\t127\t2\t1\n",
            ),
        ] {
            let altered = super::wire::json_report(&changed).expect("changed syntax");
            assert_eq!(altered, expected);
            reader
                .check(project, &altered, Outcome::Counterexample)
                .expect("reject altered guards");
        }
        let restored = super::wire::json_report(&source).expect("restored syntax");
        reader
            .check(project, &restored, Outcome::Accepted)
            .expect("restored proof");
    }

    #[test]
    fn each_json_entry_reads_the_current_text_before_handling_its_value() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &catalogue).expect("production reader");
        let path = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(path).expect("wire semantics").to_owned();
        for language in ["rust", "haskell", "ocaml", "racket"] {
            let order = format!("def {language}Json : JsonOrder :=\n  ⟨127, .keys, .integers⟩");
            assert_eq!(source.matches(&order).count(), 1);
            tree.texts.insert(
                path.to_owned(),
                source.replace(&order, &order.replace("127", "126")),
            );
            assert!(
                super::wire::check(&tree, &catalogue).is_err(),
                "accepted a stale {language} bound"
            );
            tree.texts.insert(path.to_owned(), source.clone());
        }
        let mut missing = catalogue;
        missing.retain(|entry| entry.name != "Jlreq.Wire.json_delivery_pairs");
        assert!(
            super::wire::check(&tree, &missing).is_err(),
            "unchecked JSON path"
        );
    }

    #[test]
    fn json_values_keep_delimiters_scopes_and_exact_number_tokens() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "scanText convert order.limit input",
                    "scanText convert order.limit []",
                ),
                (
                    "match jsonText 127 input with",
                    "match jsonText 0 input with",
                ),
                (
                    "let token ← jsonValue convert limit input",
                    "let token ← jsonValue convert 127 input",
                ),
                ("if (jsonSpace token.rest).isEmpty then", "if true then"),
                ("let lo := second.value", "let lo := hi"),
                ("if c.toNat < 32 then", "if c.toNat < 31 then"),
                ("65536 + (hi - 55296) * 1024", "65536 + (hi - 55296) * 1023"),
                (
                    "jsonGroup (.object entries) [fields.value.map Prod.fst]",
                    "jsonGroup (.object entries) []",
                ),
                ("names ++ items.flatMap JsonItem.scopes", "names"),
                ("items.any JsonItem.outside", "items.all JsonItem.outside"),
                (
                    "jsonArray (jsonValue convert depth) input",
                    "jsonArray (jsonAtom convert) input",
                ),
                (
                    "let following ← jsonMembers close scan tail",
                    "let following ← jsonCollection close scan tail",
                ),
                (
                    "let power ← exponentPart tail",
                    "let power ← exponentPart []",
                ),
                (
                    "let colon ← skipJsonSpace (jsonMark ':') name.rest",
                    "let colon ← skipJsonSpace (jsonMark ',') name.rest",
                ),
            ],
        )]);
    }

    #[test]
    fn the_recursive_key_and_integer_checks_reach_every_child() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "if name ∈ rest then keyCount rest else keyCount rest + 1",
                    "keyCount rest + 1",
                ),
                (
                    "fields.length = keyCount (fields.map Prod.fst)",
                    "fields.length ≥ keyCount (fields.map Prod.fst)",
                ),
                ("(fields.map fun p => uniqueKeys p.2).all id", "true"),
                (
                    "(items.map uniqueKeys).all id",
                    "(items.map uniqueKeys).any id",
                ),
                ("(fields.map fun p => integerValues p.2).all id", "true"),
                ("(items.map integerValues).all id", "true"),
                ("  | .otherNumber => false", "  | .otherNumber => true"),
                (
                    "return ⟨.otherNumber,0,[],true⟩",
                    "return ⟨.null,0,[],true⟩",
                ),
                (
                    "if uniqueKeys value then none",
                    "if !uniqueKeys value then none",
                ),
                (
                    "if integerValues value then none",
                    "if !integerValues value then none",
                ),
                (
                    "match scanText (cursorToken true haskellWidth false) haskellJson.limit input with",
                    "match scanText (cursorToken true haskellWidth false) haskellJson.limit [] with",
                ),
                (
                    "match haskellTest item.value haskellJson.second with",
                    "match haskellTest item.value haskellJson.first with",
                ),
                (
                    "| none => answer line item.value",
                    "| none => answer 0 item.value",
                ),
            ],
        )]);
    }

    #[test]
    fn conversion_bounds_cover_the_sign_and_both_endpoints() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "def racketWidth : Nat :=\n  20",
                    "def racketWidth : Nat :=\n  19",
                ),
                (
                    "digits.foldl (fun n c => 10 * n + (c.toNat - 48)) 0",
                    "digits.foldl (fun n c => 16 * n + (c.toNat - 48)) 0",
                ),
                (
                    "else if whole.length + (if countSign && negative then 1 else 0) ≤ limit then",
                    "else if whole.length ≤ limit then",
                ),
                (
                    "let z := if negative then -(n : Int) else (n : Int)\n    if -9223372036854775808",
                    "let z := (n : Int)\n    if -9223372036854775808",
                ),
                (
                    "z ≤ 9223372036854775807 then some z",
                    "z < 9223372036854775807 then some z",
                ),
                (
                    "match boundedInteger limit signed minus whole hasPoint hasPower",
                    "match boundedInteger limit signed minus whole false false",
                ),
                (
                    "let hasPower ← exponentPart rest",
                    "let hasPower ← exponentPart []",
                ),
            ],
        )]);
    }

    #[test]
    fn the_haskell_reader_counts_only_decimal_digits() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[(
                "def haskellWidth : Nat :=\n  19",
                "def haskellWidth : Nat :=\n  18",
            )],
        )]);
    }

    #[test]
    fn the_ocaml_integer_check_counts_bytes_before_conversion() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[(
                "def ocamlWidth : Nat :=\n  20",
                "def ocamlWidth : Nat :=\n  19",
            )],
        )]);
    }

    #[test]
    fn each_reader_keeps_its_conversion_and_placeholder_through_nested_values() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "let num ← convert (c :: tail.takeWhile numberChar)",
                    "let num ← decimalToken (c :: tail.takeWhile numberChar)",
                ),
                (
                    "| _ => jsonNumber convert input",
                    "| _ => jsonNumber decimalToken input",
                ),
                (
                    "| 0 => skipJsonSpace (jsonAtom convert)",
                    "| 0 => skipJsonSpace (jsonAtom decimalToken)",
                ),
                (
                    "jsonObject (jsonValue convert depth) input",
                    "jsonObject (jsonValue decimalToken depth) input",
                ),
                (
                    "| _ => jsonAtom convert input",
                    "| _ => jsonAtom decimalToken input",
                ),
                (
                    "scanText decimalToken limit input",
                    "scanText decimalToken limit []",
                ),
                (
                    "parseWith decimalToken order answer",
                    "parseWith decimalToken rustJson answer",
                ),
                ("| .otherNumber => fallback", "| .otherNumber => .null"),
                (".array (items.map (nativeValue fallback))", ".array items"),
                (
                    "(entry.1,nativeValue fallback entry.2)",
                    "(entry.1,entry.2)",
                ),
                (
                    "answer line (nativeValue fallback value)",
                    "answer line fallback",
                ),
                (
                    "parseWith decimalToken rustJson (usingValue .null answer)",
                    "parseWith decimalToken rustJson (usingValue (.number 0) answer)",
                ),
                (
                    "scanText (cursorToken true haskellWidth false) haskellJson.limit input",
                    "scanText (cursorToken true haskellWidth true) haskellJson.limit input",
                ),
                (
                    "parseWith (cursorToken false ocamlWidth true) ocamlJson (usingValue .null answer)",
                    "parseWith (cursorToken false ocamlWidth false) ocamlJson (usingValue .null answer)",
                ),
                (
                    "parseWith (cursorToken false racketWidth true) racketJson (usingValue (.number 0) answer)",
                    "parseWith (cursorToken false racketWidth true) racketJson (usingValue .null answer)",
                ),
            ],
        )]);
    }

    #[test]
    fn prefix_readers_leave_the_first_non_numeric_character_for_the_caller() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "if retry then some (false,input) else none",
                    "if retry then some (false,[]) else none",
                ),
                (
                    "optionalDigits retry input (fractionalPart input)",
                    "optionalDigits false input (fractionalPart input)",
                ),
                (
                    "| '+' :: rest | '-' :: rest => rest",
                    "| '+' :: rest | '-' :: rest => []",
                ),
                (
                    "let tail ← afterDigits (powerDigits rest)",
                    "let tail ← afterDigits rest",
                ),
                (
                    "optionalDigits retry input (powerBody input)",
                    "optionalDigits true input (powerBody input)",
                ),
                (
                    "let (whole,rest) ← integerPart body",
                    "let (whole,rest) ← integerPart input",
                ),
                (
                    "let (point,tail) ← pointPrefix retry rest",
                    "let (point,tail) ← pointPrefix retry []",
                ),
                (
                    "let (power,suffix) ← powerPrefix retry tail",
                    "let (power,suffix) ← powerPrefix retry rest",
                ),
                (
                    "boundedInteger limit signed minus whole point power",
                    "boundedInteger limit signed minus whole point false",
                ),
                (
                    "let (item,rest) ← numberPrefix retry limit signed token",
                    "let (item,rest) ← numberPrefix retry limit signed []",
                ),
                (
                    "if rest.isEmpty then some item else none",
                    "if rest.isEmpty then none else some item",
                ),
                (
                    "if (rest.takeWhile numberChar).isEmpty then some (item,rest) else none",
                    "if rest.isEmpty then some (item,rest) else none",
                ),
                (
                    "scanText (cursorToken true haskellWidth false) haskellJson.limit input",
                    "scanText (cursorToken false haskellWidth false) haskellJson.limit input",
                ),
                (
                    "parseWith (cursorToken false ocamlWidth true) ocamlJson (usingValue .null answer)",
                    "parseWith (cursorToken true ocamlWidth true) ocamlJson (usingValue .null answer)",
                ),
                (
                    "parseWith (cursorToken false racketWidth true) racketJson (usingValue (.number 0) answer)",
                    "parseWith (cursorToken true racketWidth true) racketJson (usingValue (.number 0) answer)",
                ),
            ],
        )]);
    }

    #[test]
    fn recorded_responses_reach_all_four_streams_before_the_body_handler() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "(savedParagraph reader, requestGeometry reader)",
                    "(fun _ => true, requestGeometry reader)",
                ),
                (
                    "(savedParagraph reader, requestGeometry reader)",
                    "(savedParagraph reader, fun _ _ => true)",
                ),
                (
                    "requestSpec (recordedChecks .spec) (fun _ _ _ _ => .inr \"accepted\")",
                    "headerProbe",
                ),
                (
                    "readStream (send (jsonResponse recordedProbe)) chunks",
                    "readStream (send (jsonResponse recordedProbe)) []",
                ),
                (
                    "rustWire (recordedChecks .rust,next)",
                    "rustWire (recordedChecks .haskell,next)",
                ),
                (
                    "rustWire (recordedChecks .rust,next)",
                    "haskellWire (recordedChecks .rust,next)",
                ),
                (
                    "haskellWire (recordedChecks .haskell,next)",
                    "haskellWire (recordedChecks .ocaml,next)",
                ),
                (
                    "haskellWire (recordedChecks .haskell,next)",
                    "ocamlWire (recordedChecks .haskell,next)",
                ),
                (
                    "ocamlWire (recordedChecks .ocaml,next)",
                    "ocamlWire (recordedChecks .racket,next)",
                ),
                (
                    "ocamlWire (recordedChecks .ocaml,next)",
                    "racketWire (recordedChecks .ocaml,next)",
                ),
                (
                    "racketWire (recordedChecks .racket,next)",
                    "racketWire (recordedChecks .rust,next)",
                ),
                (
                    "racketWire (recordedChecks .racket,next)",
                    "rustWire (recordedChecks .racket,next)",
                ),
                (
                    "| .spec => readStream (send (jsonResponse (requestSpec (recordedChecks .spec) next)))",
                    "| .spec => recordedStream",
                ),
            ],
        )]);
    }

    #[test]
    fn parallel_note_orientation_reaches_the_checked_request() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production parallel page");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("parallel page").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        let (guard, flipped, term, changed) = (
            "if edge.writing_mode() != mode {",
            "if edge.writing_mode() == mode {",
            "def rustWrongParallelMode (edge vertical : Bool) : Bool := edge != vertical",
            "def rustWrongParallelMode (edge vertical : Bool) : Bool := edge == vertical",
        );
        assert_eq!(source.matches(guard).count(), 1, "{guard}");
        tree.texts
            .insert(file.to_owned(), source.replace(guard, flipped));
        tree.texts.insert(model.to_owned(), terms.clone());
        assert!(super::wire::check(&tree, &list).is_err(), "{flipped}");
        assert_eq!(terms.matches(term).count(), 1, "{term}");
        tree.texts
            .insert(model.to_owned(), terms.replace(term, changed));
        super::wire::check(&tree, &list).expect("the changed guard must reach Lean");
    }

    #[test]
    fn parallel_area_reservations_use_the_complete_page_and_preserve_the_body_measure() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                &[
                    ("measured_area(band)?", "measured_area(page)?"),
                    (
                        "ParallelNoteEdge::Head => jlreq_core::ParallelNoteEdge::Head",
                        "ParallelNoteEdge::Head => jlreq_core::ParallelNoteEdge::Foot",
                    ),
                    (
                        "BlockExtent::from_units(band.line_gap)",
                        "BlockExtent::from_units(band.note_gap)",
                    ),
                    (
                        "BlockExtent::from_units(band.note_gap)",
                        "BlockExtent::from_units(band.line_gap)",
                    ),
                    ("if band.spread {", "if !band.spread {"),
                ],
            ),
            (
                "crates/jlreq-conformance/src/footnotes.rs",
                &[
                    (".with_orphan(orphan)", ".with_orphan(widow)"),
                    (".with_widow(widow)", ".with_widow(orphan)"),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    ("page.get(\"parallel_area\")", "page.get(\"labels\")"),
                    ("\"invalid parallel note area\"", "\"invalid page labels\""),
                    ("cell.checked_mul(count)", "Some(count)"),
                    (".checked_sub(cell.div_euclid(2))", ".checked_div(2)"),
                    ("line_gap: line,", "line_gap: 0,"),
                    (
                        "mode != crate::protocol::WritingMode::VerticalRl",
                        "mode == crate::protocol::WritingMode::VerticalRl",
                    ),
                    ("between.unwrap_or(line)", "line"),
                    ("page.band.is_some()", "page.band.is_none()"),
                    (
                        "\"fore-edge\" => ParallelNoteEdge::ForeEdge",
                        "\"fore-edge\" => ParallelNoteEdge::Right",
                    ),
                    ("Some(\"spread\") =>", "Some(\"page\") =>"),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "let extra := cell * count + clearance",
                        "let extra := cell * count",
                    ),
                    (
                        "if vertical then (width,height + extra,measure)",
                        "if vertical then (width + extra,height,measure)",
                    ),
                    ("if !(parallelKeys area)", "if parallelKeys area"),
                    (
                        "let some area := pageParallelArea page",
                        "let some area := noteMember \"labels\" page",
                    ),
                    ("cell < body &&", "cell ≤ body &&"),
                ],
            ),
        ]);
    }

    #[test]
    fn vertical_page_axes_and_the_orphan_minimum_reach_the_request_proof() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production page grid");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("page grid").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        for (guard, flipped, term, changed) in [
            (
                "\"vertical-rl\" => crate::protocol::WritingMode::VerticalRl,",
                "\"vertical-rl\" => crate::protocol::WritingMode::HorizontalTb,",
                "def rustVerticalPage : Bool := true",
                "def rustVerticalPage : Bool := false",
            ),
            (
                "minimum(\"orphan_minimum_lines\", \"invalid page orphan_minimum_lines\")?",
                "minimum(\"widow_minimum_lines\", \"invalid page orphan_minimum_lines\")?",
                "def rustOrphanField : String := \"orphan_minimum_lines\"",
                "def rustOrphanField : String := \"widow_minimum_lines\"",
            ),
        ] {
            assert_eq!(source.matches(guard).count(), 1, "{guard}");
            tree.texts
                .insert(file.to_owned(), source.replace(guard, flipped));
            tree.texts.insert(model.to_owned(), terms.clone());
            assert!(super::wire::check(&tree, &list).is_err(), "{flipped}");
            assert_eq!(terms.matches(term).count(), 1, "{term}");
            tree.texts
                .insert(model.to_owned(), terms.replace(term, changed));
            super::wire::check(&tree, &list).expect("the changed guard must reach Lean");
        }
    }

    #[test]
    fn requested_grids_preserve_metric_order_boundaries_and_the_selected_page() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "lines_per_column: count(\"lines_per_column\", \"invalid page lines_per_column\")?,\n        columns: count(",
                        "columns: count(\"lines_per_column\", \"invalid page lines_per_column\")?,\n        lines_per_column: count(",
                    ),
                    (
                        "counts,\n        line_gap,\n        column_gap,",
                        "counts,\n        line_gap: column_gap,\n        column_gap: line_gap,",
                    ),
                    (
                        "value.get(field).map_or(Ok(1), |n| {",
                        "value.get(field).map_or(Ok(2), |n| {",
                    ),
                    ("if value == 0 {", "if value == 1 {"),
                    (
                        "let limits = line_minima(page)?;",
                        "let limits = line_minima(value)?;",
                    ),
                    (
                        "minimum(\"widow_minimum_lines\", \"invalid page widow_minimum_lines\")?",
                        "minimum(\"orphan_minimum_lines\", \"invalid page widow_minimum_lines\")?",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "let measure := em * characters",
                        "let measure := em * lines",
                    ),
                    (
                        "let inline := measure * columns + columnGap * (columns - 1)",
                        "let inline := measure * columns + columnGap * columns",
                    ),
                    (
                        "let block := em * lines + lineGap * (lines - 1)",
                        "let block := em * lines + lineGap * lines",
                    ),
                    (
                        "if vertical then (block,inline,measure) else (inline,block,measure)",
                        "if vertical then (inline,block,measure) else (inline,block,measure)",
                    ),
                    (
                        "  | .rust => decide (0 ≤ n ∧ n ≤ 65535) && !decide (n = 0)",
                        "  | .rust => decide (0 ≤ n ∧ n ≤ 65536) && !decide (n = 0)",
                    ),
                    (
                        "  match noteMember \"page\" request with",
                        "  match noteMember \"blocks\" request with",
                    ),
                    (
                        "  if !(noteMember \"labels\" page).all (requestedLabels reader) then",
                        "  if !(noteMember \"labels\" page).all savedNull then",
                    ),
                    (
                        "  let _ ← pageMetrics reader page",
                        "  let _ ← pageMetrics .spec page",
                    ),
                    (
                        "  let _ ← lineMinima reader page",
                        "  let _ ← lineMinima .spec page",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn recorded_grid_uses_the_same_geometry_without_reading_blocks() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/sample_engine.rs",
                &[
                    (
                        "let Ok(input) = validation::read_document_grid(request) else {",
                        "let Ok(input) = read_document(request) else {",
                    ),
                    (
                        "validation::expected_grid(input.grid, expected)",
                        "validation::expected_grid(None, expected)",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "let Some(page) = document.get(\"page\") else {",
                        "let Some(page) = document.get(\"blocks\") else {",
                    ),
                    (
                        "return empty_document(document, None);",
                        "return Err(ValidationError::message(\"missing page\"));",
                    ),
                    (
                        "empty_document(document, Some((dimensions, direction, limits)))",
                        "empty_document(document, None)",
                    ),
                    (
                        "let mut input = read_document_grid(value)?;",
                        "let mut input = empty_document(document, None)?;",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn rule_names_must_be_distinct_nonempty_json_strings() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "def ruleString : JsonDatum → Option String\n  | .text chars => some (String.ofList chars)",
                    "def ruleString : JsonDatum → Option String\n  | .text chars => some \"\"",
                ),
                ("let name ← ruleString first", "let name ← ruleString .null"),
                (
                    "let others ← collectRules rest",
                    "let others ← collectRules []",
                ),
                ("return name :: others", "return others ++ [name]"),
                (
                    "| .array items => !items.isEmpty && insertRules [] items",
                    "| .array items => insertRules [] items",
                ),
                (
                    "decide (0 < label.length) && !seen.contains label && insertRules (label :: seen) rest",
                    "decide (0 < label.length) && !seen.contains label && insertRules seen rest",
                ),
                (
                    "!items.isEmpty && items.all hasRuleText &&",
                    "items.isEmpty && items.all hasRuleText &&",
                ),
                (
                    "decide (keyCount ((items.filterMap ruleString).map String.toList) = items.length)",
                    "decide (keyCount ((items.filterMap ruleString).map String.toList) ≤ items.length)",
                ),
                (
                    "| some name => decide (0 < name.length)",
                    "| some name => true",
                ),
                (
                    "let names ← collectRules items",
                    "let names ← collectRules []",
                ),
                (
                    "return !names.isEmpty && freshRules [] names",
                    "return freshRules [] names",
                ),
            ],
        )]);
    }

    #[test]
    fn envelope_lookup_preserves_distinct_decoded_names_in_any_order() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "if key = name.toList then some value else memberValue name rest",
                    "if key ≠ name.toList then some value else memberValue name rest",
                ),
                (
                    "then some value else memberValue name rest",
                    "then some value else none",
                ),
                (
                    "memberValue \"protocol\" fields >>= ruleString",
                    "memberValue \"id\" fields >>= ruleString",
                ),
                (
                    "memberValue \"spec\" fields >>= ruleString",
                    "memberValue \"protocol\" fields >>= ruleString",
                ),
                ("memberValue \"id\" fields >>= ruleString", "none"),
                (
                    "memberValue \"request\" fields,",
                    "memberValue \"id\" fields,",
                ),
                (
                    "memberValue \"expected\" fields,",
                    "memberValue \"rules\" fields,",
                ),
                ("memberValue \"rules\" fields,", "none,"),
                (
                    "fields.all (fun field => headerName field.1)",
                    "fields.any (fun field => headerName field.1)",
                ),
                (
                    "[\"protocol\",\"spec\",\"id\",\"request\",\"expected\",\"rules\"].contains (String.ofList key)",
                    "[\"protocol\",\"spec\",\"id\",\"request\",\"expected\"].contains (String.ofList key)",
                ),
            ],
        )]);
    }

    #[test]
    fn the_rust_metadata_comparison_reaches_the_envelope_proof() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production envelope");
        let file = "crates/jlreq-conformance/src/sample_engine.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("header").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        let field = "fields.contains_key(\"expected\") != fields.contains_key(\"rules\")";
        let predicate = "def rustMismatch (expected rules : Bool) : Bool :=\n  expected != rules";
        assert_eq!(source.matches(field).count(), 1);
        tree.texts.insert(
            file.to_owned(),
            source.replace(field, &field.replace("!=", "==")),
        );
        assert!(super::wire::check(&tree, &list).is_err());
        assert_eq!(terms.matches(predicate).count(), 1);
        tree.texts.insert(
            model.to_owned(),
            terms.replace(predicate, &predicate.replace("!=", "==")),
        );
        super::wire::check(&tree, &list).expect("the reversed comparison must reach Lean");
    }

    #[test]
    fn envelope_diagnostics_follow_all_ten_checks() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "h.version == some paragraphProtocol || h.version == some documentProtocol",
                    "h.version == some paragraphProtocol",
                ),
                (
                    "let supported := h.revision == some specRevision",
                    "let supported := true",
                ),
                (
                    "let identified := decide (0 < (h.identifier.getD \"\").length)",
                    "let identified := decide (0 ≤ (h.identifier.getD \"\").length)",
                ),
                (
                    "if !h.request.isSome then some 4",
                    "if h.request.isSome then some 4",
                ),
                (
                    "if !objectBody h.request then some 5",
                    "if !objectBody h.request then some 4",
                ),
                ("if !h.closed then some 6", "if h.closed then some 6"),
                (
                    "if mismatch h.expected.isSome h.rules.isSome then some 7",
                    "if mismatch h.rules.isSome h.rules.isSome then some 7",
                ),
                (
                    "if !labels names then some 8",
                    "if !labels names then some 9",
                ),
                (
                    "if !recorded h answer then some 9",
                    "if recorded h answer then some 9",
                ),
                (
                    "| 7 => \"expected and rules must occur together\"",
                    "| 7 => \"invalid suite rules\"",
                ),
                (
                    "| 8 => \"invalid suite rules\"",
                    "| 8 => \"invalid expected response\"",
                ),
                (
                    "| .object fields => inspectHeader mismatch labels recorded (projectHeader fields)",
                    "| .object fields => inspectHeader mismatch labels recorded (projectHeader [])",
                ),
                ("| some (.object _) => true", "| some (.object _) => false"),
                (
                    "| 0 => \"message must be an object\"",
                    "| 0 => \"invalid JSON\"",
                ),
            ],
        )]);
    }

    #[test]
    fn the_haskell_metadata_guard_rejects_an_unpaired_recording() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[(
                "def haskellMismatch (expected rules : Bool) : Bool :=\n  !(expected == rules)",
                "def haskellMismatch (expected rules : Bool) : Bool :=\n  !(expected != rules)",
            )],
        )]);
    }

    #[test]
    fn recorded_endnotes_keep_their_own_anchor_range_and_continuation() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "NoteChannel::End => &self.endnote,",
                        "NoteChannel::End => &self.last,",
                    ),
                    (
                        "let moved = last.at != part.at;",
                        "let moved = last.at == part.at;",
                    ),
                    ("if last.mark != part.mark", "if last.mark == part.mark"),
                    ("|| last.end != start", "|| last.end < start"),
                    (
                        "|| previous != moved.then_some(last.at)",
                        "|| previous != moved.then_some(part.at)",
                    ),
                    (
                        "self.verify_link(&part, (start, previous), NoteChannel::End)?;",
                        "self.verify_link(&part, (start, previous), NoteChannel::Margin)?;",
                    ),
                    (
                        "positive_i32(row.get(\"measure\"), \"note measure\")?;",
                        "non_negative_i32(row.get(\"measure\"), \"note measure\")?;",
                    ),
                    (
                        "self.endnote.take().is_some_and(|part| part.next.is_some())",
                        "self.endnote.take().is_some_and(|part| part.next.is_none())",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "let prior := if isEndnote then endnote else margin",
                        "let prior := margin",
                    ),
                    (
                        "let moved := last.address != part.address",
                        "let moved := last.address == part.address",
                    ),
                    (
                        "last.anchor == part.anchor && last.stop == start &&",
                        "last.anchor == part.anchor || last.stop == start &&",
                    ),
                    (
                        "previous == (if moved then some last.address else none)",
                        "previous == (if moved then some part.address else none)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn recorded_interlinear_space_is_an_optional_positive_length() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "if let Some(before) = row.get(\"interlinear_before\") {",
                        "if let Some(before) = row.get(\"measure\") {",
                    ),
                    (
                        "positive_i32(Some(before), \"interlinear_before\")?;",
                        "non_negative_i32(Some(before), \"interlinear_before\")?;",
                    ),
                    (
                        "\"measure\",\n                    \"interlinear_before\",",
                        "\"measure\",",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "def recordedLength : Option JsonDatum → Bool\n  | none => true",
                        "def recordedLength : Option JsonDatum → Bool\n  | none => false",
                    ),
                    (
                        "| some (.number value) => (positiveUnit (some value)).isSome",
                        "| some (.number value) => true",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn recorded_margin_notes_keep_one_kind_beyond_the_first_note() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        ".is_some_and(|previous| previous != kind)",
                        ".is_some_and(|previous| previous == kind)",
                    ),
                    (".replace(kind)", ".replace(\"sidenote\")"),
                    (
                        "if (side && row.contains_key(\"footnote\"))",
                        "if (side && !row.contains_key(\"footnote\"))",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "previous.any (fun seen => seen != kind)",
                        "previous.any (fun seen => seen == kind)",
                    ),
                    (
                        "recordedMargins (some kind) rest",
                        "recordedMargins none rest",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn every_sidenote_requires_a_positive_depth_and_representable_outer_edge() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "positive_i32(line.get(\"block_extent\"), \"sidenote depth\")?",
                        "non_negative_i32(line.get(\"block_extent\"), \"sidenote depth\")?",
                    ),
                    (
                        "x.checked_add(depth).ok_or(\"invalid sidenote position\")?",
                        "x.saturating_add(depth)",
                    ),
                    (
                        "validate_separator(required(fields, \"rule\")?, (edge, side), first)?;",
                        "validate_separator(required(fields, \"rule\")?, (edge, side), true)?;",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "if depth == 0 then false else decide (left + depth ≤ limit)",
                        "decide (left + depth ≤ limit)",
                    ),
                    (
                        "if depth == 0 then false else decide (left + depth ≤ limit)",
                        "if depth == 0 then false else decide (left + depth < limit)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn recorded_columns_may_skip_empty_slots_but_must_partition_the_rows() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "previous.is_some_and(|prior| prior >= index)",
                        "previous.is_some_and(|prior| prior > index)",
                    ),
                    ("previous = Some(index);", "previous = Some(0);"),
                    ("|| start != *cursor", "|| start == *cursor"),
                    (
                        "offset(row.get(\"column\"), \"column\")? != index",
                        "offset(row.get(\"column\"), \"column\")? == index",
                    ),
                    (
                        "non_negative_i32(row.get(\"column\"), \"column\")? >= columns",
                        "non_negative_i32(row.get(\"column\"), \"column\")? > columns",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "previous.any (fun prior => decide (prior ≥ index))",
                        "previous.any (fun prior => decide (prior > index))",
                    ),
                    (
                        "recordedColumns (some index) finish stop tail",
                        "recordedColumns none finish stop tail",
                    ),
                    (
                        "occupiedColumn previous index cursor start && decide (start < finish)",
                        "occupiedColumn previous index cursor start && decide (start ≤ finish)",
                    ),
                    ("!decide (index ≥ count)", "!decide (index > count)"),
                ],
            ),
        ]);
    }

    #[test]
    fn the_ocaml_metadata_comparison_reaches_the_envelope_proof() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[(
                "def ocamlMismatch (expected rules : Bool) : Bool :=\n  expected != rules",
                "def ocamlMismatch (expected rules : Bool) : Bool :=\n  expected == rules",
            )],
        )]);
    }

    #[test]
    fn the_racket_metadata_comparison_reaches_the_envelope_proof() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[(
                "def racketMismatch (expected rules : Bool) : Bool :=\n  !(expected == rules)",
                "def racketMismatch (expected rules : Bool) : Bool :=\n  !(expected != rules)",
            )],
        )]);
    }

    #[test]
    fn the_envelope_handler_preserves_diagnostics_and_the_selected_body() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "h.version == some paragraphProtocol && !checks.1 answer",
                    "h.version == some documentProtocol && !checks.1 answer",
                ),
                (
                    "h.version == some documentProtocol && !checks.2 (h.request.getD .null) answer",
                    "h.version == some documentProtocol && !checks.2 answer answer",
                ),
                (
                    "if h.version == some paragraphProtocol then checks.1 answer",
                    "if h.version == some paragraphProtocol then !checks.1 answer",
                ),
                (
                    "if h.version == some documentProtocol then checks.2 (h.request.getD .null) answer",
                    "if h.version == some documentProtocol then checks.2 answer answer",
                ),
                (
                    "| some index => .inl (\"line \" ++ toString line ++ \": \" ++ headerMessage index)",
                    "| some index => .inl (\"line \" ++ toString (line + 1) ++ \": \" ++ headerMessage index)",
                ),
                (
                    "next line (h.version.getD \"\") (h.identifier.getD \"\") (h.request.getD .null)",
                    "next line (h.version.getD \"\") (h.identifier.getD \"\") (h.expected.getD .null)",
                ),
                (
                    "envelopeIssue rustMismatch incrementalRules (rustRecording checks)",
                    "envelopeIssue rustMismatch incrementalRules (racketRecording checks)",
                ),
                (
                    "envelopeIssue haskellMismatch countedRules (recordedCase checks)",
                    "envelopeIssue haskellMismatch countedRules (fun _ _ => true)",
                ),
                (
                    "envelopeIssue ocamlMismatch countedRules (recordedCase checks)",
                    "envelopeIssue ocamlMismatch incrementalRules (recordedCase checks)",
                ),
                (
                    "envelopeIssue racketMismatch incrementalRules (racketRecording checks)",
                    "envelopeIssue racketMismatch countedRules (racketRecording checks)",
                ),
                (
                    "earliest (envelopeChecks (recordedCase checks) value)) next",
                    "earliest (envelopeChecks (recordedCase checks) value)) (fun _ _ _ _ => .inr \"\")",
                ),
            ],
        )]);
    }

    #[test]
    fn malformed_prefixes_do_not_depend_on_unreached_body_or_record_checks() {
        wire_rejects(&[(
            "proofs/lean/Jlreq/Wire.lean",
            &[
                (
                    "earliest (envelopeChecks (fun _ _ => true) input)",
                    "earliest (envelopeChecks (fun _ _ => false) input)",
                ),
                (
                    "| some code => .inl (lineReason line (headerMessage code))",
                    "| some code => .inl (lineReason line (headerMessage (code + 1)))",
                ),
                ("| none => .inr \"accepted\"", "| none => .inl \"accepted\""),
                (
                    "readStream (send (jsonResponse headerProbe)) chunks",
                    "readStream (send (jsonResponse headerProbe)) []",
                ),
                (
                    "rustMessages (rustTree (rustRequest handlers.1 handlers.2))",
                    "rustMessages (rustTree (ocamlRequest handlers.1 handlers.2))",
                ),
                (
                    "haskellMessages (haskellTree (haskellRequest handlers.1 handlers.2))",
                    "haskellMessages (haskellTree (rustRequest handlers.1 handlers.2))",
                ),
                (
                    "ocamlMessages (ocamlTree (ocamlRequest handlers.1 handlers.2))",
                    "ocamlMessages (ocamlTree (racketRequest handlers.1 handlers.2))",
                ),
                (
                    "racketMessages (racketTree (racketRequest handlers.1 handlers.2))",
                    "racketMessages (racketTree (haskellRequest handlers.1 handlers.2))",
                ),
            ],
        )]);
    }

    const SCRIPT_MODEL: &str = "proofs/lean/Jlreq/Wire.lean";
    const SUBSCRIPT_EDITS: [(&str, &str); 2] = [
        (
            "some \"subscript\" => some true\n      | some \"superscript\"",
            "some \"subscript\" => some false\n      | some \"superscript\"",
        ),
        (
            "some \"subscript\" => some true\n        | _ => none",
            "some \"subscript\" => some false\n        | _ => none",
        ),
    ];

    #[test]
    fn subscript_mutations_change_one_reader_at_a_time() {
        let root = workspace_root().expect("workspace");
        let tree = Tree::load(&root).expect("tracked sources");
        let original = tree.text(SCRIPT_MODEL).expect("wire model");
        let branch = "some \"subscript\" => some true";
        assert_eq!(original.matches(branch).count(), SUBSCRIPT_EDITS.len());
        let mut variants = std::collections::BTreeSet::new();
        for (before, after) in SUBSCRIPT_EDITS {
            let changed = original.replace(before, after);
            assert_eq!(changed.matches(branch).count(), 1, "changed both readers");
            assert!(variants.insert(changed));
        }
    }

    #[test]
    fn script_sides_require_a_document_and_a_script_construct() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "validate_text(&text, TextFormat::Document)?;",
                        "validate_text(&text, TextFormat::Paragraph)?;",
                    ),
                    (
                        "validate_text(value, TextFormat::Paragraph)",
                        "validate_text(value, TextFormat::Document)",
                    ),
                    (
                        "kind == \"script\" && matches!(format, TextFormat::Document)",
                        "kind == \"reference-mark\" && matches!(format, TextFormat::Document)",
                    ),
                    (
                        "&[\"superscript\", \"subscript\"]",
                        "&[\"superscript\", \"lower\"]",
                    ),
                ],
            ),
            (
                "crates/jlreq-conformance/src/sample_engine/protocol.rs",
                &[
                    (
                        "None => Ok(ScriptPosition::Superscript),",
                        "None => Ok(ScriptPosition::Subscript),",
                    ),
                    (
                        "\"subscript\" => Ok(ScriptPosition::Subscript),",
                        "\"subscript\" => Ok(ScriptPosition::Superscript),",
                    ),
                    ("script_position(entry)?,", "ScriptPosition::Superscript,"),
                ],
            ),
            (SCRIPT_MODEL, &SUBSCRIPT_EDITS),
        ]);
    }

    #[test]
    fn the_exclusive_column_limit_reaches_the_recorded_document_proof() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production document");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("recorded column limit").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        let field = "non_negative_i32(row.get(\"column\"), \"column\")? >= columns";
        let predicate = "def insidePage (count index : Nat) : Bool := !decide (index ≥ count)";
        assert_eq!(source.matches(field).count(), 1);
        tree.texts.insert(
            file.to_owned(),
            source.replace(
                field,
                "non_negative_i32(row.get(\"column\"), \"column\")? > columns",
            ),
        );
        assert!(super::wire::check(&tree, &list).is_err());
        assert_eq!(terms.matches(predicate).count(), 1);
        tree.texts.insert(
            model.to_owned(),
            terms.replace(
                predicate,
                "def insidePage (count index : Nat) : Bool := !decide (index > count)",
            ),
        );
        super::wire::check(&tree, &list).expect("the reversed comparison must reach Lean");
    }

    #[test]
    fn saved_documents_check_the_columns_of_even_a_single_line() {
        let expected_rows = "grid.zip(expected.get(\"lines\").and_then(Value::as_array))";
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    expected_rows,
                    "grid.zip(expected.get(\"lines\").and_then(Value::as_array).filter(|rows| rows.len() > 1))",
                ),
                (
                    expected_rows,
                    "grid.zip(expected.get(\"spreads\").and_then(Value::as_array))",
                ),
            ],
        )]);
    }

    #[test]
    fn saved_documents_bind_shape_dimensions_occupied_rows_and_request_priority() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "let Some(dimensions) = expected.get(\"grid\")",
                        "let Some(dimensions) = expected.get(\"lines\")",
                    ),
                    (
                        "\"width\":width, \"height\":height, \"line_extent\":page.metrics.line_extent",
                        "\"width\":height, \"height\":width, \"line_extent\":page.metrics.line_extent",
                    ),
                    (
                        "actual.as_ref().unwrap_or(&Value::Null) != dimensions",
                        "actual.as_ref().unwrap_or(&Value::Null) == dimensions",
                    ),
                    (
                        "positive_i32(grid.get(key), key)?;",
                        "non_negative_i32(grid.get(key), key)?;",
                    ),
                    (
                        "validate_document_rows(response, !grid.is_null())?",
                        "validate_document_rows(response, grid.is_null())?",
                    ),
                    (
                        "for item in array(required(response, \"diagnostics\")?, \"diagnostics\")?",
                        "for item in array(required(response, \"lines\")?, \"diagnostics\")?",
                    ),
                    (
                        "validate_diagnostic(required(note, \"diagnostic\")?)?",
                        "validate_diagnostic(required(note, \"block_id\")?)?",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "insidePage count.val n.toNat",
                        "insidePage n.toNat count.val",
                    ),
                    (
                        "noteNumber \"line_extent\" grid",
                        "noteNumber \"height\" grid",
                    ),
                    (
                        "savedPartition reader leaves lines && savedRows reader lines",
                        "savedPartition reader leaves lines || savedRows reader lines",
                    ),
                    (
                        "recordedGrid true (gridRequest page) (some shown)",
                        "recordedGrid true none (some shown)",
                    ),
                    (
                        "lines.all (fitsSavedPage reader columns)",
                        "lines.any (fitsSavedPage reader columns)",
                    ),
                    (
                        "if hasRefusal value then savedDocumentRefusal reader value",
                        "if !hasRefusal value then savedDocumentRefusal reader value",
                    ),
                    (
                        "savedContinuous reader value && gridMatches reader page none",
                        "savedContinuous reader value || gridMatches reader page none",
                    ),
                    (
                        "savedBlockDiagnostic reader))] value",
                        "savedBlockLine reader))] value",
                    ),
                    (
                        "noteField \"spreads\" value, noteField \"lines\" value",
                        "noteField \"lines\" value, noteField \"spreads\" value",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn parallel_note_page_parity_reaches_the_recorded_row_proof() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production parallel note references");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree
            .text(file)
            .expect("parallel note references")
            .to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        let (guard, flipped, term, changed) = (
            "if page.rem_euclid(2) != 0 {",
            "if page.rem_euclid(2) == 0 {",
            "def rustUnpaired (page : Nat) : Bool := page % 2 != 0",
            "def rustUnpaired (page : Nat) : Bool := page % 2 == 0",
        );
        assert_eq!(source.matches(guard).count(), 1, "{guard}");
        tree.texts
            .insert(file.to_owned(), source.replace(guard, flipped));
        tree.texts.insert(model.to_owned(), terms.clone());
        assert!(super::wire::check(&tree, &list).is_err(), "{flipped}");
        assert_eq!(terms.matches(term).count(), 1, "{term}");
        tree.texts
            .insert(model.to_owned(), terms.replace(term, changed));
        super::wire::check(&tree, &list).expect("the changed guard must reach Lean");
    }

    #[test]
    fn parallel_note_marks_are_due_on_the_facing_page() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "self.pending.remove(&(at.0, id, start));",
                        "self.pending.clear();",
                    ),
                    ("!notes.pending.is_empty()", "notes.pending.is_empty()"),
                    ("row.get(\"parallel_note\")", "row.get(\"endnote\")"),
                    (
                        "notes.parallel.is_some_and(|part| part.next.is_some())",
                        "notes.parallel.is_some_and(|part| part.next.is_none())",
                    ),
                    (
                        "self.pending.insert((next, part.mark.0, part.mark.1));",
                        "self.pending.insert((page, part.mark.0, part.mark.1));",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    ("state.pending.isEmpty", "true"),
                    ("!rustUnpaired page", "rustUnpaired page"),
                    ("(here.1 + 1,piece.anchor)", "(here.1,piece.anchor)"),
                    (
                        "savedPresent \"parallel_note\" row",
                        "savedPresent \"endnote\" row",
                    ),
                    (
                        "state.parallel.all (fun part => part.next.isNone)",
                        "state.parallel.all (fun part => part.next.isSome)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn the_repeat_separator_branch_reaches_the_saved_note_proof() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production document");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("note separator").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        let field = "if !first {";
        let predicate = "def rustRepeatedSeparator (first : Bool) : Bool :=\n  !first";
        assert_eq!(source.matches(field).count(), 1);
        tree.texts
            .insert(file.to_owned(), source.replace(field, "if first {"));
        assert!(super::wire::check(&tree, &list).is_err());
        assert_eq!(terms.matches(predicate).count(), 1);
        tree.texts.insert(
            model.to_owned(),
            terms.replace(
                predicate,
                "def rustRepeatedSeparator (first : Bool) : Bool :=\n  first",
            ),
        );
        super::wire::check(&tree, &list).expect("the reversed comparison must reach Lean");
    }

    const NOTE_VALIDATOR_CHANGES: &[(&str, &str)] = &[
        (
            "x < top || x.checked_add(thickness).is_none()",
            "x <= top || x.checked_add(thickness).is_none()",
        ),
        (
            "y.checked_add(thickness).is_none_or(|edge| edge > top)",
            "y.checked_add(thickness).is_none_or(|edge| edge >= top)",
        ),
        (
            "positive_i32(rule.get(\"length\"), \"separator length\")",
            "non_negative_i32(rule.get(\"length\"), \"separator length\")",
        ),
        (
            "self.ids.contains(id) || self.last.as_ref().is_some_and(|last| last.at == at)",
            "self.body.contains(id) || self.last.as_ref().is_some_and(|last| last.at == at)",
        ),
        (
            "self.marks.insert((id, start));",
            "self.marks.insert((id, 0));",
        ),
        ("|| last.end != start", "|| last.end == start"),
        (
            "last.next != moved.then_some(part.at)",
            "last.next != moved.then_some(last.at)",
        ),
        (
            "previous != moved.then_some(last.at)",
            "previous != moved.then_some(part.at)",
        ),
        (
            "if !self.marks.contains(&part.mark) {",
            "if self.marks.contains(&part.mark) {",
        ),
        (
            "self.verify_link(&part, (start, previous), NoteChannel::End)?;",
            "self.verify_link(&part, (start, previous), NoteChannel::Margin)?;",
        ),
        (
            "x.checked_add(depth).ok_or(\"invalid sidenote position\")",
            "x.checked_sub(depth).ok_or(\"invalid sidenote position\")",
        ),
        ("(edge, side), first)?;", "(edge, side), !first)?;"),
        (
            "notes.endnote.is_some_and(|part| part.next.is_some())",
            "notes.endnote.is_some_and(|part| part.next.is_none())",
        ),
        (
            "notes.last.is_some_and(|part| part.next.is_some())",
            "notes.last.is_some_and(|part| part.next.is_none())",
        ),
        ("validate_footnotes(lines)?;", "validate_footnotes(&[])?;"),
    ];

    #[test]
    fn saved_rows_bind_body_marks_links_and_both_note_channels() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                NOTE_VALIDATOR_CHANGES,
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "!rustRepeatedSeparator first",
                        "rustRepeatedSeparator first",
                    ),
                    (
                        "decide (edge ≤ x) && decide (x + width ≤ 2147483647)",
                        "decide (edge < x) && decide (x + width ≤ 2147483647)",
                    ),
                    (
                        "    else decide (y + width ≤ edge)",
                        "    else decide (y + width < edge)",
                    ),
                    (
                        "(\"thickness\",savedMeasure reader .dimension)",
                        "(\"thickness\",savedMeasure reader .extent)",
                    ),
                    (
                        "(\"interlinear_before\",savedMeasure reader .dimension)",
                        "(\"interlinear_before\",savedMeasure reader .extent)",
                    ),
                    (
                        "(\"measure\",savedMeasure reader .dimension)",
                        "(\"measure\",savedMeasure reader .extent)",
                    ),
                    (
                        "if ending then state.ending else state.margin",
                        "if ending then state.margin else state.ending",
                    ),
                    ("(\"rule\",check)", "(\"line\",check)"),
                    (
                        "savedMark reader),(\"previous\",savedLink reader)",
                        "savedMark reader),(\"previous\",savedNull)",
                    ),
                    (
                        "if ending then state.margin else some piece",
                        "if ending then some piece else state.margin",
                    ),
                    (
                        "state.seen.notes.contains name",
                        "state.seen.body.contains name",
                    ),
                    (
                        "state.ending.all (fun part => part.next.isNone)",
                        "state.ending.all (fun part => part.next.isSome)",
                    ),
                    (
                        "if rows.any hasSavedNote then",
                        "if rows.all hasSavedNote then",
                    ),
                    (
                        "savedRowFold reader emptyNotes rows",
                        "savedRowFold reader emptyNotes []",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn the_leading_table_rule_reaches_the_recorded_fragment_proof() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production document");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("table flags").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        let field = "!flag(\"leading_rule\")?";
        let predicate = "def rustMissingRule (leading : Bool) : Bool :=\n  !leading";
        assert_eq!(source.matches(field).count(), 1);
        tree.texts.insert(
            file.to_owned(),
            source.replace(field, "flag(\"leading_rule\")?"),
        );
        assert!(super::wire::check(&tree, &list).is_err());
        assert_eq!(terms.matches(predicate).count(), 1);
        tree.texts.insert(
            model.to_owned(),
            terms.replace(
                predicate,
                "def rustMissingRule (leading : Bool) : Bool :=\n  leading",
            ),
        );
        super::wire::check(&tree, &list).expect("the reversed comparison must reach Lean");
    }

    #[test]
    fn saved_table_and_illustration_checks_bind_their_fields_and_links() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "(start == 0) != previous.is_none()",
                        "(start == 0) == previous.is_none()",
                    ),
                    ("(start > 0 && caption)", "(start > 0 || caption)"),
                    (
                        "(next.is_none() && !trailing)",
                        "(next.is_some() && !trailing)",
                    ),
                    ("flag(\"header\")?;", "flag(\"caption\")?;"),
                    (
                        "range(required(data, \"rows\")?, \"table rows\")?",
                        "offset_pair(required(data, \"rows\")?, \"table rows\")?",
                    ),
                    (
                        "offset_pair(value, \"footnote continuation\").map(Some)",
                        "range(value, \"footnote continuation\").map(Some)",
                    ),
                    ("validate_figure(figure)?;", "validate_table(figure)?;"),
                    ("validate_table(table)?;", "validate_figure(table)?;"),
                    (
                        "offset(anchor.get(\"offset\"), \"anchor offset\")?;\n    enum_string(",
                        "offset(anchor.get(\"offset\"), \"anchor offset\")? + 1;\n    enum_string(",
                    ),
                    (
                        "\"inline-start\",\n            \"inline-end\",\n        ],\n    )?;\n    validate_size(required(data, \"size\")?)",
                        "\"inline-start\",\n            \"inline\",\n        ],\n    )?;\n    validate_size(required(data, \"size\")?)",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    ("!rustMissingRule leading", "rustMissingRule leading"),
                    ("decide (a > 0) == !first", "decide (a > 0) == first"),
                    ("first == decide (a = 0)", "first != decide (a = 0)"),
                    ("!last || flag", "last || flag"),
                    (
                        "(\"rows\",savedRange reader .run),(\"previous\",savedLink reader)",
                        "(\"rows\",savedRange reader .run),(\"previous\",savedNull)",
                    ),
                    ("(\"header\",savedFlag)", "(\"header\",savedNull)"),
                    (
                        "\"inline-start\",\"inline-end\"",
                        "\"inline-start\",\"after\"",
                    ),
                    ("(\"offset\",savedOrdinal)", "(\"offset\",savedNull)"),
                    (
                        "(\"illustration\",savedPicture reader)",
                        "(\"illustration\",savedTable reader)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn the_blank_page_check_reaches_the_label_proof() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production document");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("page labels").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        let field = "if blank {";
        let predicate = "def rustBlankPage (blank : Bool) : Bool :=\n  blank";
        assert_eq!(source.matches(field).count(), 1);
        tree.texts.insert(
            file.to_owned(),
            source.replace(field, &field.replace("blank", "!blank")),
        );
        assert!(super::wire::check(&tree, &list).is_err());
        assert_eq!(terms.matches(predicate).count(), 1);
        tree.texts.insert(
            model.to_owned(),
            terms.replace(predicate, &predicate.replace("  blank", "  !blank")),
        );
        super::wire::check(&tree, &list).expect("the reversed comparison must reach Lean");
    }

    #[test]
    fn the_saved_partition_binds_the_columns_labels_and_row_cursor() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        ".get(start..end)\n            .ok_or(\"column exceeds the line array\")?",
                        ".get(..end)\n            .ok_or(\"column exceeds the line array\")?",
                    ),
                    (
                        "offset(row.get(\"column\"), \"column\")? != index",
                        "offset(row.get(\"column\"), \"column\")? == index",
                    ),
                    (
                        "validate_labels(page, columns.is_empty())?",
                        "validate_labels(page, false)?",
                    ),
                    ("if cursor != lines.len() {", "if cursor > lines.len() {"),
                    ("previous = Some(side);", "previous = None;"),
                    (
                        "offset(spread.get(\"index\"), \"spread index\")? != index || pages.is_empty()",
                        "offset(spread.get(\"index\"), \"spread index\")? != index && pages.is_empty()",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        ".ocaml => takeListedRows count accepts rows",
                        ".ocaml => some rows",
                    ),
                    (
                        "(rows.take count).length == count",
                        "(rows.take count).length != count",
                    ),
                    ("!rustBlankPage blank", "rustBlankPage blank"),
                    ("recordedAddress page index", "recordedAddress index page"),
                    (
                        "let labels := pageLabels reader columns.isEmpty fields",
                        "let labels := pageLabels reader false fields",
                    ),
                    (
                        "!pageOutOfOrder spread number prior (actual,side)",
                        "pageOutOfOrder spread number prior (actual,side)",
                    ),
                    (
                        "spread == index && !pages.isEmpty",
                        "spread == index || !pages.isEmpty",
                    ),
                    (
                        "some (_,_,_,remaining) => remaining.isEmpty",
                        "some (_,_,_,remaining) => !remaining.isEmpty",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn the_continuous_spread_test_reaches_the_saved_document_proof() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production document");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("continuous layout").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        let field = "else if !spreads.is_empty() {";
        let predicate = "def rustUnexpectedSpreads (empty : Bool) : Bool :=\n  !empty";
        assert_eq!(source.matches(field).count(), 1);
        tree.texts.insert(
            file.to_owned(),
            source.replace(field, &field.replace('!', "")),
        );
        assert!(super::wire::check(&tree, &list).is_err());
        assert_eq!(terms.matches(predicate).count(), 1);
        tree.texts.insert(
            model.to_owned(),
            terms.replace(predicate, &predicate.replace('!', "")),
        );
        super::wire::check(&tree, &list).expect("the reversed comparison must reach Lean");
    }

    #[test]
    fn continuous_records_require_the_grid_and_each_block_identifier() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "validate_document_rows(response, !grid.is_null())",
                        "validate_document_rows(response, grid.is_null())",
                    ),
                    (
                        "only_fields(row, &[\"block_id\", \"line\"], \"document line\")",
                        "only_fields(row, &[\"block_id\", \"line\", \"column\"], \"document line\")",
                    ),
                    (
                        "non_empty_string(note.get(\"block_id\"), \"block id\")",
                        "string(note.get(\"block_id\"), \"block id\")",
                    ),
                    (
                        "validate_diagnostic(required(note, \"diagnostic\")?)",
                        "validate_diagnostic(required(note, \"line\")?)",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "| .rust => !rustUnexpectedSpreads empty",
                        "| .rust => rustUnexpectedSpreads empty",
                    ),
                    (
                        "(\"block_id\",hasRuleText),(\"line\",savedLine reader)",
                        "(\"block_id\",hasRuleText),(\"line\",savedDiagnostic reader)",
                    ),
                    (
                        "(\"diagnostic\",savedDiagnostic reader)",
                        "(\"diagnostic\",savedLine reader)",
                    ),
                    ("(\"grid\",savedNull)", "(\"grid\",hasRuleText)"),
                    (
                        "(\"spreads\",savedSpreads reader)",
                        "(\"spreads\",savedNull)",
                    ),
                ],
            ),
        ]);
    }

    #[test]
    fn the_heading_start_comparison_reaches_the_recorded_refusal_proof() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("sources");
        let mut errors = Vec::new();
        let list = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::wire::check(&tree, &list).expect("production document");
        let file = "crates/jlreq-conformance/src/validation.rs";
        let model = "proofs/lean/Jlreq/Wire.lean";
        let source = tree.text(file).expect("document refusal").to_owned();
        let terms = tree.text(model).expect("definitions").to_owned();
        let field = "if start != 0 {";
        let predicate = "def rustPartialHeading (start : Int) : Bool :=\n  start != 0";
        assert_eq!(source.matches(field).count(), 1);
        tree.texts.insert(
            file.to_owned(),
            source.replace(field, &field.replace("!=", "==")),
        );
        assert!(super::wire::check(&tree, &list).is_err());
        assert_eq!(terms.matches(predicate).count(), 1);
        tree.texts.insert(
            model.to_owned(),
            terms.replace(predicate, &predicate.replace("!=", "==")),
        );
        super::wire::check(&tree, &list).expect("the reversed comparison must reach Lean");
    }

    #[test]
    fn document_refusals_validate_the_identifier_reason_and_endpoints() {
        wire_rejects(&[
            (
                "crates/jlreq-conformance/src/validation.rs",
                &[
                    (
                        "    \"compose.transition-limit\",\n];",
                        "    \"compose.search-limit\",\n];",
                    ),
                    (
                        "| \"compose.transition-limit\"\n                    | \"layout.heading-does-not-fit\"",
                        "| \"compose.search-limit\"\n                    | \"layout.heading-does-not-fit\"",
                    ),
                    (
                        "non_empty_string(body.remove(\"block_id\").as_ref()",
                        "string(body.remove(\"block_id\").as_ref()",
                    ),
                    (
                        "\"illustration range\")? != (0, 0)",
                        "\"illustration range\")? == (0, 0)",
                    ),
                    (
                        "range(required(&body, \"range\")?, \"footnote range\")",
                        "offset_pair(required(&body, \"range\")?, \"footnote range\")",
                    ),
                    (
                        "return validate_response(&serde_json::json!({\"refusal\":body}));",
                        "return Ok(());",
                    ),
                ],
            ),
            (
                "proofs/lean/Jlreq/Wire.lean",
                &[
                    (
                        "savedChoice [\"compose.transition-limit\",\"compose.construct-limit\"",
                        "savedChoice [\"compose.search-limit\",\"compose.construct-limit\"",
                    ),
                    (
                        "| \"compose.transition-limit\" | \"compose.construct-limit\"",
                        "| \"compose.search-limit\" | \"compose.construct-limit\"",
                    ),
                    (
                        "| .heading => !rustPartialHeading a",
                        "| .heading => !rustPartialHeading b",
                    ),
                    (
                        "| .whole => !decide (a > b) && !decide (a ≠ 0)",
                        "| .whole => !decide (a > b) && !decide (a = 0)",
                    ),
                    (
                        "(\"range\",savedRange reader .whole)",
                        "(\"range\",savedRange reader .refusal)",
                    ),
                    (
                        "\"compose.construct-limit\" | \"compose.tab-stop-limit\" | \"layout.heading-does-not-fit\" => .heading",
                        "\"compose.tab-stop-limit\" | \"layout.heading-does-not-fit\" => .heading",
                    ),
                    (
                        "| .object => a == 0 && b == 0",
                        "| .object => a == 0 || b == 0",
                    ),
                    (
                        "| .passage => decide (a < b)",
                        "| .passage => decide (a ≤ b)",
                    ),
                    ("| .unknown => false", "| .unknown => true"),
                ],
            ),
        ]);
    }

    #[test]
    fn saved_paragraphs_bind_the_placement_and_line_checks() {
        wire_rejects(&[(
            "crates/jlreq-conformance/src/validation.rs",
            &[
                (
                    "non_negative_i32(line.get(\"inline_extent\"),",
                    "i32_value(line.get(\"inline_extent\"),",
                ),
                (
                    "if side != \"before\" && side != \"after\"",
                    "if side != \"before\" || side != \"after\"",
                ),
                (
                    "origin.len() != 1 || !(origin.contains_key",
                    "origin.len() == 1 || !(origin.contains_key",
                ),
                (
                    "\"identity\", \"rotate-clockwise\", \"tate-chu-yoko\"",
                    "\"identity\", \"rotate-counterclockwise\", \"tate-chu-yoko\"",
                ),
                (
                    "non_negative_i32(placement.get(\"advance\"),",
                    "i32_value(placement.get(\"advance\"),",
                ),
                (
                    "non_empty_string(diagnostic.get(\"jlreq\"),",
                    "string(diagnostic.get(\"jlreq\"),",
                ),
                (
                    "if value.is_empty() {\n        Err(format!(\"{name} must not be empty\").into())",
                    "if !value.is_empty() {\n        Err(format!(\"{name} must not be empty\").into())",
                ),
            ],
        )]);
    }

    #[test]
    fn expansion_refuses_a_different_fraction_or_rounding_rule() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        let arithmetic = "crates/jlreq-core/src/arith.rs";
        let adjustment = "crates/jlreq-core/src/pipeline/adjustment.rs";
        let model = "proofs/lean/Jlreq/Expansion.lean";
        let rejects = |source: &Tree| {
            super::Projection::Expansion
                .finding(source, &catalogue)
                .is_some()
        };
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!rejects(&tree));
        for (path, before, after) in [
            (adjustment, "Em720::new(240)", "Em720::new(239)"),
            (
                adjustment,
                "if !matches!((before, after), (19, 27) | (27, 19))",
                "if matches!((before, after), (19, 27) | (27, 19))",
            ),
            (arithmetic, "PER_EM: u16 = 720_u16", "PER_EM: u16 = 721_u16"),
            (arithmetic, "remainder != 0_u64", "remainder == 0_u64"),
            (
                arithmetic,
                "size.checked_mul(u64::from(units))",
                "size.checked_add(u64::from(units))",
            ),
            (
                arithmetic,
                "resolve_720_units(size, self.0)",
                "resolve_720_units(size, 1)",
            ),
            (model, "if size * 240 % 720 = 0", "if size * 240 % 720 = 1"),
        ] {
            let original = tree.text(path).expect("production module").to_owned();
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), original.replace(before, after));
            assert!(rejects(&tree), "accepted {after} in {path}");
            tree.texts.insert(path.to_owned(), original);
        }
    }

    #[test]
    fn expansion_refuses_missing_caps_changed_residuals_and_lost_shares() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("tracked sources");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        super::expansion::check(&tree, &catalogue).expect("unmodified expansion");
        let path = "crates/jlreq-core/src/pipeline/adjustment.rs";
        let original = tree.text(path).expect("adjustment module").to_owned();
        for (before, after) in [
            ("*site_stage == stage", "*site_stage != stage"),
            (
                "take = remaining.min(capacity)",
                "take = remaining.max(capacity)",
            ),
            (
                "*residual || bounded.is_some_and",
                "*residual && bounded.is_some_and",
            ),
            ("(2..=3).contains(&stage)", "(1..=3).contains(&stage)"),
            ("cap.map_or(amount, |cap|", "cap.map_or(0, |cap|"),
            (
                "WeightedLevel::for_weights(\n        amount,",
                "WeightedLevel::for_weights(\n        0,",
            ),
            (
                "level.floor_share(*weight, *capacity)",
                "level.floor_share(1_i32, *capacity)",
            ),
            (
                "scratch.assigned.push(share);",
                "scratch.assigned.push(0_i64);",
            ),
            (
                "scratch.remainder_eligible.push(fractional);",
                "scratch.remainder_eligible.push(!fractional);",
            ),
            (
                "level.target.checked_sub(assigned)",
                "level.target.checked_add(assigned)",
            ),
            (
                "scratch.assigned.push(amount.max(0_i64).min(*capacity));",
                "scratch.assigned.push(amount.max(0_i64));",
            ),
            (
                "clamped_wide_difference(i64::from(cap), i64::from(*adjustment))",
                "clamped_wide_sum(i64::from(cap), i64::from(*adjustment))",
            ),
            (
                "clamped_metric_sum(*adjustment, clamp_i32(*addition))",
                "clamped_metric_difference(*adjustment, clamp_i32(*addition))",
            ),
        ] {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            tree.texts
                .insert(path.to_owned(), original.replace(before, after));
            assert!(
                super::expansion::check(&tree, &catalogue).is_err(),
                "accepted {after}"
            );
        }
    }

    #[test]
    fn the_final_dot_priority_requires_the_right_note_and_its_wording() {
        let root = workspace_root().expect("workspace");
        let mut tree = Tree::load(&root).expect("repository");
        let mut errors = Vec::new();
        let catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let name = "Jlreq.LineComposition.final_dot_priority";
        let mut redirected = catalogue.clone();
        let entry = redirected
            .iter_mut()
            .find(|entry| entry.name == name)
            .expect("final dot");
        entry.spec = "D.2#4".to_owned();
        let wrong_note = super::spec_findings(&tree, &redirected);
        assert!(
            wrong_note.iter().any(|line| line.contains(name)),
            "accepted D.2 note 4 for {name}: {wrong_note:?}"
        );
        let html = include_str!("../../spec/snapshot/index.html");
        tree.texts.insert(
            "spec/snapshot/index.html".to_owned(),
            html.replace("優先順位は第3段階", "優先順位は第4段階"),
        );
        let findings = super::spec_findings(&tree, &catalogue);
        assert!(
            findings.iter().any(|line| line.contains(name)),
            "accepted a different priority for {name}: {findings:?}"
        );
    }

    #[test]
    fn a_real_document_cannot_replace_the_rounding_decision() {
        let root = workspace_root().expect("workspace");
        let tree = Tree::load(&root).expect("repository");
        let mut errors = Vec::new();
        let mut catalogue = entries(tree.text(super::CATALOGUE).expect("catalogue"), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let name = "Jlreq.Appendix.least_units";
        let entry = catalogue
            .iter_mut()
            .find(|entry| entry.name == name)
            .expect("rounding theorem");
        entry.spec = "docs/adr/0038-the-lean-theorem-layer.md".to_owned();
        let findings = super::spec_findings(&tree, &catalogue);
        assert!(
            findings.iter().any(|finding| finding.contains(name)),
            "accepted an unrelated ADR for {name}: {findings:?}"
        );
    }

    #[test]
    fn the_package_in_this_tree_holds_given_an_audit_that_lists_every_entry() {
        let root = workspace_root().expect("the workspace root");
        let tree = Tree::load(&root).expect("the tree reads");
        let catalogue = tree
            .text("proofs/lean/THEOREMS.toml")
            .expect("the catalogue is in the tree");
        let mut read = Vec::new();
        let audit = entries(catalogue, &mut read)
            .iter()
            .map(|entry| {
                format!(
                    "{}\tpropext,Classical.choice,Quot.sound\t{}\t{}\n",
                    entry.name, entry.elaborated, entry.witness
                )
            })
            .collect::<Vec<String>>()
            .concat();
        assert!(read.is_empty(), "{read:#?}");
        assert!(!audit.is_empty(), "the catalogue names a theorem");
        let (census, findings) = check(&tree, "audit.tsv", &audit);
        assert!(findings.is_empty(), "{census}: {findings:#?}");
    }
}
