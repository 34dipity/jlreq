// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `purity` gate.
//!
//! Checks the invariants around the facade, dependency-free core, conformance product and the repository's own tooling:
//!
//! - `jlreq-core` has no dependencies and remains `#![no_std]` plus `alloc`;
//! - `jlreq` depends only on the selected text stack, SHA-2 and the core;
//! - `jlreq-conformance` depends only on the core and its product/test tooling;
//! - `xtask` depends only on its Rust reader and SHA-2, with `quote` restricted to development dependencies for AST replay;
//! - core source names neither floating-point types nor floating-point literals;
//! - core source writes a `kani::` path only in a `kani_laws.rs` module its parent declares `#[cfg(kani)]`, the one place `xtask kani` reads a harness;
//! - every manifest declares only its ordinary or development-only graph dependencies, and the crate-graph table in `docs/design/api-spine.md` holds the ordinary rows.
//!
//! A row governs what a manifest declares and nothing further.
//! What a permitted crate brings with it — `syn` brings `unicode-ident` — is no row's to name; `cargo deny` holds the whole resolved graph, its versions, licenses and sources (`deny.toml`).
//!
//! The private module-layer direction is checked separately by `xtask direction`, while `just no-std` and `just wasm` compile the portability half of this guarantee.
//! The seam scanner retained below has an empty production roster and is exercised only by fixtures so restoring a retired cross-crate seam cannot silently pass.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::kani;
use crate::shared::{self, CoreCrate, Gate};

/// The `purity` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: "purity",
    purpose: concat!(
        "every crate declares only what its row of the crate graph permits, the layout ",
        "core stays no_std and writes no floating point, and it names Kani only in its ",
        "cfg(kani) harness modules"
    ),
    reference: concat!(
        "docs/adr/0001-no-std-no-io-no-font-in-core.md, ",
        "docs/adr/0005-integer-layout-units.md, ",
        "docs/adr/0015-the-crate-graph-and-the-inline-line-seam.md ",
        "and the crate graph in docs/design/api-spine.md"
    ),
    run,
};

/// One row of the crate-graph table in `docs/design/api-spine.md`.
#[derive(Debug)]
struct Adjacency {
    /// The package name, as the crate's own manifest declares it.
    crate_name: &'static str,
    /// Named dependencies admitted in normal, development and build tables.
    /// Rows remain in dependency order.
    may_depend_on: &'static [&'static str],
    /// Additional named dependencies admitted only in development tables.
    may_develop_on: &'static [&'static str],
}

impl Adjacency {
    /// The permitted dependencies, as a violation message should read them.
    fn permitted(&self) -> String {
        quoted(&self.may_depend_on.iter().copied().collect())
    }

    fn permits(&self, dependency: &DeclaredDependency) -> bool {
        dependency.kind.permits(DependencyMembership {
            ordinary: self.may_depend_on.contains(&dependency.name.as_str()),
            development_only: self.may_develop_on.contains(&dependency.name.as_str()),
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct DependencyMembership {
    ordinary: bool,
    development_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DependencyKind {
    Normal,
    Development,
    Build,
}

impl DependencyKind {
    const fn permits(self, membership: DependencyMembership) -> bool {
        membership.ordinary || (matches!(self, Self::Development) && membership.development_only)
    }

    const fn table_name(self) -> &'static str {
        match self {
            Self::Normal => "dependencies",
            Self::Development => "dev-dependencies",
            Self::Build => "build-dependencies",
        }
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct DeclaredDependency {
    name: String,
    kind: DependencyKind,
}

/// The crate graph, transcribed rather than derived from the manifests it checks.
const CRATE_GRAPH: &[Adjacency] = &[
    Adjacency {
        crate_name: "jlreq-core",
        may_depend_on: &[],
        may_develop_on: &[],
    },
    Adjacency {
        crate_name: "jlreq",
        may_depend_on: &[
            "font-test-data",
            "fontique",
            "harfrust",
            "icu_segmenter",
            "jlreq-core",
            "rwml-fonts",
            "sha2",
            "unicode-bidi",
        ],
        may_develop_on: &[],
    },
    Adjacency {
        crate_name: "jlreq-conformance",
        may_depend_on: &[
            "jlreq-core",
            "serde_json",
            "harfrust",
            "icu_segmenter",
            "sha2",
            "tokio",
        ],
        may_develop_on: &[],
    },
    Adjacency {
        crate_name: "xtask",
        may_depend_on: &["proc-macro2", "sha2", "syn"],
        may_develop_on: &["quote"],
    },
];

/// The document that publishes the crate graph for a reader.
const SPINE: &str = "docs/design/api-spine.md";

/// The heading of the section in [`SPINE`] whose table is the crate graph.
const GRAPH_HEADING: &str = "## Crate graph";

/// Crates in the graph that `shared::core_crates` does not yield, with the member path `Cargo.toml` spells for each.
///
/// The conformance suite is deliberately not core — it is a `std` program that reads its own case files (`docs/adr/0006`) — but it is a row of the crate graph all the same, and so is the facade.
/// So is `xtask`, which is tooling rather than a product: the program that holds the graph is held by it, so a dependency it adds is an edit to its row here and in the spine, and not only to its own manifest.
/// Their manifests are therefore read here.
/// The name is verified against the manifest rather than assumed from the path, so this pair cannot rot into applying one crate's row to another.
const NON_CORE_GRAPH_MEMBERS: &[(&str, &str)] = &[
    ("jlreq", "crates/jlreq"),
    ("jlreq-conformance", CONFORMANCE),
    ("xtask", "xtask"),
];

const CONFORMANCE: &str = "crates/jlreq-conformance";

/// One type in the retired cross-crate seam model, retained for parser regression tests.
#[derive(Debug)]
struct SeamType {
    /// The type's name, as `docs/design/api-spine.md` spells it.
    name: &'static str,
    /// The crate whose functions build one.
    producer: &'static str,
    /// The crate whose functions read one.
    consumer: &'static str,
    /// The milestone the spine's file map places the type in.
    ///
    /// A seam type absent at or past its own milestone is a violation, and one that is not due yet is reported without failing.
    /// That distinction is data in this table rather than an early return, because a gate commissioned to prove "the seam is connected" (ADR 0015) must not print that sentence over a type nobody wrote.
    milestone: &'static str,
}

/// Historical fixture milestone.
const REACHED: &str = "M0";

/// Historical fixture owner.
const SEAM_OWNER: &str = "jlreq-unit";

/// The crate root, as `shared::relative_name` spells it.
const LIB: &str = "lib.rs";

/// The one file name a Kani harness module may have (`xtask kani`).
const HARNESS: &str = "kani_laws.rs";

/// Production has no retired cross-crate seam; the public facade/core boundary uses the core API.
const SEAM: &[SeamType] = &[];

/// One core crate's sources, read once and stripped to code.
#[derive(Debug)]
struct Sources {
    /// The package name, as its own manifest declares it.
    crate_name: String,
    /// Every source file, named relative to `src`, with comments and literals removed.
    files: Vec<(String, String)>,
}

/// Check every crate and gather the findings.
/// Takes no arguments.
fn run(_arguments: &[String]) -> io::Result<Vec<String>> {
    let core = shared::core_crates()?;
    let mut violations = Vec::new();
    let mut notes = Vec::new();
    let manifests = check_crate_graph(&core, &mut violations)?;
    let conformance = shared::workspace_root()?.join(CONFORMANCE);
    check_runner(&conformance.join("src"), &mut violations)?;

    let sources = read_sources(&core)?;
    for each in &sources {
        check_files(each, &mut violations);
    }
    for (each, read) in core.iter().zip(&sources) {
        check_kani(&each.directory.join("src"), read, &mut violations)?;
    }
    check_seam(&sources, &mut violations, &mut notes);

    println!(
        "purity: examined {manifests} manifest(s) against the crate graph's {rows} row(s), \
         {crates} core crate(s), {files} source file(s), and {seam} seam type(s)",
        rows = CRATE_GRAPH.len(),
        crates = sources.len(),
        files = sources.iter().map(|each| each.files.len()).sum::<usize>(),
        seam = SEAM.len(),
    );
    for note in &notes {
        println!("purity: {note}");
    }
    Ok(violations)
}

/// Reject any dependency the crate graph does not permit, any crate it does not describe, and any difference between it and the table the spine publishes.
///
/// Returns how many manifests it read.
fn check_crate_graph(core: &[CoreCrate], violations: &mut Vec<String>) -> io::Result<usize> {
    let root = shared::workspace_root()?;
    let mut described = BTreeSet::new();

    for each in core {
        described.insert(each.name.clone());
        let manifest = fs::read_to_string(each.directory.join("Cargo.toml"))?;
        check_row(&each.name, &manifest, violations);
    }

    for (name, member) in NON_CORE_GRAPH_MEMBERS {
        let manifest = fs::read_to_string(root.join(member).join("Cargo.toml"))?;
        if package_name(&manifest) != Some(*name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "`{member}/Cargo.toml` does not declare the package `{name}`; the \
                     crate-graph member list in xtask/src/purity.rs has gone stale"
                ),
            ));
        }
        described.insert((*name).to_owned());
        check_row(name, &manifest, violations);
    }

    for row in CRATE_GRAPH {
        if !described.contains(row.crate_name) {
            violations.push(format!(
                "{name}: the crate graph names it but the workspace has no such crate; the \
                 table in xtask/src/purity.rs has gone stale",
                name = row.crate_name
            ));
        }
    }

    check_published_graph(&fs::read_to_string(root.join(SPINE))?, violations);
    core.len()
        .checked_add(NON_CORE_GRAPH_MEMBERS.len())
        .ok_or_else(|| io::Error::other("crate count overflow"))
}

/// Hold the crate-graph table in the spine to [`CRATE_GRAPH`], in both directions.
///
/// The table is what a reader consults and the constant is what this gate enforces, so a row that differs between them is a graph the gate would enforce without anyone having read it, or one a reader would trust without the gate holding it.
fn check_published_graph(spine: &str, violations: &mut Vec<String>) {
    let published = published_graph(spine, violations);
    if published.is_empty() {
        violations.push(format!(
            "{SPINE}: has no crate-graph table under `{GRAPH_HEADING}`; the graph this gate \
             enforces is published there (ADR 0015)"
        ));
        return;
    }
    let mut seen = BTreeSet::new();
    for (crate_name, permitted) in &published {
        if !seen.insert(crate_name.as_str()) {
            violations.push(format!(
                "{SPINE}: the crate graph gives `{crate_name}` more than one row"
            ));
            continue;
        }
        let Some(row) = CRATE_GRAPH.iter().find(|row| row.crate_name == crate_name) else {
            violations.push(format!(
                "{SPINE}: the crate graph has a row for `{crate_name}`, which the graph in \
                 xtask/src/purity.rs does not describe"
            ));
            continue;
        };
        let enforced: BTreeSet<&str> = row.may_depend_on.iter().copied().collect();
        let listed: BTreeSet<&str> = permitted.iter().map(String::as_str).collect();
        if listed != enforced {
            violations.push(format!(
                "{SPINE}: the crate graph lets `{crate_name}` depend on {listed}, and the graph \
                 in xtask/src/purity.rs permits {enforced}",
                listed = quoted(&listed),
                enforced = row.permitted()
            ));
        }
    }
    for row in CRATE_GRAPH {
        if !seen.contains(row.crate_name) {
            violations.push(format!(
                "{SPINE}: the crate graph has no row for `{name}`, which the graph in \
                 xtask/src/purity.rs describes",
                name = row.crate_name
            ));
        }
    }
}

/// The rows of the table under [`GRAPH_HEADING`], in the order they are written: each crate and the crates it may depend on.
///
/// The section's first table line is the header, and a line of dashes is the separator; every other table line is a row.
/// A row has two cells: the first is one backticked name, and the second lists the permitted crates, each one backticked name, separated by commas, or is the word `nothing` for a row that permits nothing.
/// A row or a list item written any other way is a violation rather than a line passed over, because what this reader skipped the comparison would never see: a cell reading ``| `xtask` | `proc-macro2`, `syn`, quote |`` would otherwise hold as the two crates the gate permits while the table names three.
fn published_graph(spine: &str, violations: &mut Vec<String>) -> Vec<(String, Vec<String>)> {
    let mut rows = Vec::new();
    let mut inside = false;
    let mut header_read = false;
    for line in spine.lines() {
        let line = line.trim();
        if line.starts_with("## ") {
            inside = line == GRAPH_HEADING;
            header_read = false;
            continue;
        }
        if !inside {
            continue;
        }
        let Some(cells) = line
            .strip_prefix('|')
            .and_then(|rest| rest.strip_suffix('|'))
        else {
            continue;
        };
        let cells: Vec<&str> = cells.split('|').collect();
        if !header_read {
            header_read = true;
            continue;
        }
        if is_separator(&cells) {
            continue;
        }
        let [first, second] = cells.as_slice() else {
            violations.push(format!(
                "{SPINE}: the crate-graph line {line:?} has {count} cells, and a row has two: a \
                 crate and what it may depend on",
                count = cells.len()
            ));
            continue;
        };
        let Some(crate_name) = backticked(first) else {
            violations.push(format!(
                "{SPINE}: the crate-graph line {line:?} does not name its crate as one \
                 backticked name"
            ));
            continue;
        };
        let permitted = permitted_crates(crate_name, second, violations);
        rows.push((crate_name.to_owned(), permitted));
    }
    rows
}

/// Whether a table line is the separator under the header: every cell dashes, colons for alignment allowed.
fn is_separator(cells: &[&str]) -> bool {
    cells.iter().all(|cell| {
        let cell = cell.trim();
        cell.contains('-') && cell.chars().all(|character| matches!(character, '-' | ':'))
    })
}

/// The crates one row's second cell permits.
///
/// The cell is the word `nothing`, or a comma-separated list whose every item is one backticked name; an item that is not is reported under the row's crate and left out.
fn permitted_crates(crate_name: &str, cell: &str, violations: &mut Vec<String>) -> Vec<String> {
    if cell.trim() == "nothing" {
        return Vec::new();
    }
    let mut permitted = Vec::new();
    for item in cell.split(',') {
        match backticked(item) {
            Some(name) => permitted.push(name.to_owned()),
            None => violations.push(format!(
                "{SPINE}: the crate graph's row for `{crate_name}` lists {item:?}, which is not one \
                 backticked crate name; a row names each crate it permits in backticks, separated \
                 by commas, or reads `nothing`",
                item = item.trim()
            )),
        }
    }
    permitted
}

/// The name inside a cell or list item that is exactly one backticked name.
fn backticked(text: &str) -> Option<&str> {
    let name = text.trim().strip_prefix('`')?.strip_suffix('`')?;
    (!name.is_empty() && !name.contains('`')).then_some(name)
}

/// A set of crate names, as a violation message should read them.
fn quoted(names: &BTreeSet<&str>) -> String {
    if names.is_empty() {
        return "nothing at all".to_owned();
    }
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Reject any dependency the crate's own row of the graph does not permit.
///
/// A crate the graph does not describe is itself a violation rather than an unchecked crate, so adding a workspace member without a row fails the gate instead of quietly escaping it.
fn check_row(crate_name: &str, manifest: &str, violations: &mut Vec<String>) {
    let Some(row) = CRATE_GRAPH.iter().find(|row| row.crate_name == crate_name) else {
        violations.push(format!(
            "{crate_name}: is a workspace crate that the crate graph in \
             xtask/src/purity.rs does not describe; the table has gone stale (see the crate \
             graph in docs/design/api-spine.md)"
        ));
        return;
    };
    for dependency in declared_dependencies(manifest) {
        if !row.permits(&dependency) {
            violations.push(format!(
                "{crate_name}: declares `{dependency}` in [{table}]; its ordinary graph row permits \
                 {permitted}, with development-only additions {development} (ADR 0044)",
                dependency = dependency.name,
                table = dependency.kind.table_name(),
                development = quoted(&row.may_develop_on.iter().copied().collect()),
                permitted = row.permitted()
            ));
        }
    }
}

/// Check every runner and protocol module, including files that both binaries use.
fn check_runner(directory: &Path, violations: &mut Vec<String>) -> io::Result<()> {
    let mut required = BTreeSet::from(["main.rs", "runner.rs", "validation.rs", "protocol/mod.rs"]);
    for source in shared::rust_sources(directory)? {
        let name = shared::repository_path(&source, directory)?;
        if matches!(name.as_str(), "sample_engine.rs" | "footnotes.rs")
            || name.starts_with("sample_engine/")
            || name.starts_with("footnotes/")
        {
            continue;
        }
        let parsed = crate::lints::Source::parse(&name, fs::read_to_string(&source)?)
            .map_err(|error| io::Error::other(format!("{name}: {error}")))?;
        let obscured = crate::lints::has_redirect_or_opaque_macro(&parsed);
        let code = crate::syntax::code_skeleton(&parsed.text)?;
        if !code.trim().is_empty() {
            required.remove(name.as_str());
        }
        let tokens = runner_tokens(&code)?;
        if tokens.contains(&"jlreq_core") {
            violations.push(format!(
                "jlreq-conformance: {name} refers to `jlreq_core` outside the sample engine"
            ));
        }
        if obscured
            || tokens
                .windows(2)
                .any(|pair| matches!(pair, ["mod", "sample_engine" | "footnotes"]))
        {
            violations.push(format!(
                "jlreq-conformance: {name} loads a sample module or obscures the source of runner code"
            ));
        }
    }
    for name in required {
        violations.push(format!(
            "jlreq-conformance: {name} has no runner or protocol code"
        ));
    }
    Ok(())
}

/// Keep token boundaries and treat raw identifiers as ordinary names.
fn runner_tokens(code: &str) -> io::Result<Vec<&str>> {
    let ranges = crate::syntax::token_ranges(code).map_err(|e| io::Error::other(e.to_string()))?;
    ranges
        .into_iter()
        .map(|range| {
            let token = code
                .get(range)
                .ok_or_else(|| io::Error::other("invalid token range"))?;
            Ok(token.strip_prefix("r#").unwrap_or(token))
        })
        .collect()
}

/// Read every core crate's sources once, stripped to code.
fn read_sources(core: &[CoreCrate]) -> io::Result<Vec<Sources>> {
    let mut all = Vec::new();
    for each in core {
        let directory = each.directory.join("src");
        let mut files = Vec::new();
        for source in shared::rust_sources(&directory)? {
            files.push((
                shared::repository_path(&source, &directory)?,
                crate::syntax::code_skeleton(&fs::read_to_string(&source)?)?,
            ));
        }
        all.push(Sources {
            crate_name: each.name.clone(),
            files,
        });
    }
    Ok(all)
}

/// Require `#![no_std]` and reject floating point in every source file of one crate.
fn check_files(sources: &Sources, violations: &mut Vec<String>) {
    let crate_name = &sources.crate_name;
    if !sources.files.iter().any(|(name, _)| name == LIB) {
        violations.push(format!("{crate_name}: has no src/lib.rs"));
    }

    for (name, code) in &sources.files {
        if name == LIB && !code.lines().any(|line| line.trim() == "#![no_std]") {
            violations.push(format!(
                "{crate_name}: {name} does not declare `#![no_std]` (ADR 0001)"
            ));
        }
        if let Some(token) = float_token(code) {
            violations.push(format!(
                "{crate_name}: {name} uses `{token}`; layout arithmetic is integer (ADR 0005)"
            ));
        }
        if let Some(literal) = float_literal(code) {
            violations.push(format!(
                "{crate_name}: {name} writes the floating-point literal `{literal}`; layout \
                 arithmetic is integer (ADR 0005)"
            ));
        }
    }
}

/// Hold every `kani::` path in one core crate to a `kani_laws.rs` module its parent declares `#[cfg(kani)]`.
///
/// The core depends on nothing, and `kani` is a crate that only `cargo kani` supplies, under `cfg(kani)` alone.
/// A path to it anywhere else is a dependency an ordinary build fails on, or a harness `xtask kani` never runs, and a harness module declared any other way is compiled where Kani is not.
fn check_kani(source: &Path, sources: &Sources, violations: &mut Vec<String>) -> io::Result<()> {
    let crate_name = &sources.crate_name;
    for (name, code) in &sources.files {
        let path = Path::new(name);
        if path.file_name() != Some(OsStr::new(HARNESS)) {
            if names_kani(code) {
                violations.push(format!(
                    "{crate_name}: {name} writes a `kani::` path outside a `{HARNESS}` module; \
                     the core depends on nothing, and Kani exists only under `cfg(kani)` \
                     (xtask kani)"
                ));
            }
            continue;
        }
        let parents: Vec<PathBuf> = match path.parent().filter(|each| !each.as_os_str().is_empty())
        {
            None => vec![PathBuf::from(LIB)],
            Some(directory) => vec![directory.with_extension("rs"), directory.join("mod.rs")],
        };
        let Some(parent) = parents.iter().find(|parent| {
            fs::metadata(source.join(parent)).is_ok_and(|metadata| metadata.is_file())
        }) else {
            violations.push(format!(
                "{crate_name}: {name} has no parent module file to declare it, so no build \
                 compiles it"
            ));
            continue;
        };
        let declaring = format!("{crate_name}: {}", parent.display());
        if let Some(finding) =
            kani::declaration_finding(&declaring, &fs::read_to_string(source.join(parent))?)
        {
            violations.push(finding);
        }
    }
    Ok(())
}

/// Whether code names a path whose segment is `kani`, as a whole word followed by `::`.
///
/// The code has had its comments and literals removed, so prose or a string that mentions one does not count, and `cfg(kani)` and `kani_laws` are not paths into the crate.
fn names_kani(code: &str) -> bool {
    code.match_indices("kani").any(|(index, word)| {
        starts_a_word(code, index)
            && code
                .get(index..)
                .and_then(|tail| tail.strip_prefix(word))
                .is_some_and(|rest| rest.trim_start().starts_with("::"))
    })
}

/// Check that every seam type is owned by `jlreq-unit` and has both of its ends.
fn check_seam(sources: &[Sources], violations: &mut Vec<String>, notes: &mut Vec<String>) {
    let code: Vec<(&str, String)> = sources
        .iter()
        .map(|each| {
            let joined = each
                .files
                .iter()
                .map(|(_, code)| code.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            (each.crate_name.as_str(), joined)
        })
        .collect();

    for seam in SEAM {
        check_seam_type(seam, &code, violations, notes);
    }
}

/// Check one seam type against the code of every core crate.
///
/// A type no crate declares is a violation once its own milestone has been reached, and a note before then.
/// The absent case is the one this check was commissioned for — a seam with nothing on the far end — so it cannot be the case the gate says nothing about.
fn check_seam_type(
    seam: &SeamType,
    code: &[(&str, String)],
    violations: &mut Vec<String>,
    notes: &mut Vec<String>,
) {
    let declaring: Vec<(&str, Declared)> = code
        .iter()
        .filter_map(|(crate_name, code)| {
            declaration_of(code, seam.name).map(|kind| (*crate_name, kind))
        })
        .collect();

    if declaring.is_empty() {
        let absent = format!(
            "`{name}` is declared by no crate; the seam carries it from `{producer}` to \n             `{consumer}`",
            name = seam.name,
            producer = seam.producer,
            consumer = seam.consumer
        );
        if seam.milestone <= REACHED {
            violations.push(format!(
                "{SEAM_OWNER}: {absent}, and the API spine places it in {milestone}, which \n                 this workspace has reached (ADR 0015)",
                milestone = seam.milestone
            ));
        } else {
            notes.push(format!(
                "{absent}; it arrives at {milestone}, so neither end was examined",
                milestone = seam.milestone
            ));
        }
        return;
    }

    for (crate_name, _) in &declaring {
        if *crate_name != SEAM_OWNER {
            violations.push(format!(
                "{crate_name}: declares `{name}`; every type crossing the seam is owned by \
                 `{SEAM_OWNER}`, so that neither `{producer}` nor `{consumer}` names a type \
                 the other owns (ADR 0015)",
                name = seam.name,
                producer = seam.producer,
                consumer = seam.consumer
            ));
        }
    }

    let opaque = declaring
        .iter()
        .any(|(crate_name, kind)| *crate_name == SEAM_OWNER && *kind == Declared::Struct);
    if !opaque {
        return;
    }
    let Some((_, owning_code)) = code.iter().find(|(name, _)| *name == SEAM_OWNER) else {
        return;
    };

    let functions = inherent_public_functions(owning_code, seam.name);
    if !functions.iter().any(Signature::is_constructor) {
        violations.push(format!(
            "{SEAM_OWNER}: `{name}` has no public constructor, so its producer `{producer}` \
             cannot build one: a seam readable at one end and not writable at the other is a \
             seam with nothing on the far end (ADR 0012, ADR 0015)",
            name = seam.name,
            producer = seam.producer
        ));
    }
    if !functions.iter().any(Signature::is_accessor) {
        violations.push(format!(
            "{SEAM_OWNER}: `{name}` has no public accessor, so its consumer `{consumer}` \
             cannot read one: a seam writable at one end and not readable at the other is a \
             seam with nothing on the far end (ADR 0012, ADR 0015)",
            name = seam.name,
            consumer = seam.consumer
        ));
    }
}

/// Collect the dependency names and table kinds a manifest declares.
///
/// A deliberate hand-rolled scan rather than a TOML parser.
/// It reads repository manifests in their maintained style rather than implementing the complete TOML or Cargo grammar.
/// It retains normal, development and build scopes for ordinary and target-specific tables and subtables.
fn declared_dependencies(manifest: &str) -> BTreeSet<DeclaredDependency> {
    let mut names = BTreeSet::new();
    let mut table_kind = None;

    for line in manifest.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            let header = header.trim();
            if let Some((kind, name)) = dependency_subtable(header) {
                names.insert(DeclaredDependency {
                    name: name.to_owned(),
                    kind,
                });
                table_kind = None;
            } else {
                table_kind = dependency_table_kind(header);
            }
            continue;
        }

        if let Some(kind) = table_kind
            && let Some((key, _)) = line.split_once('=')
        {
            let key = key.trim().trim_matches('"');
            if !key.is_empty() {
                names.insert(DeclaredDependency {
                    name: key.to_owned(),
                    kind,
                });
            }
        }
    }

    names
}

fn dependency_table_kind(header: &str) -> Option<DependencyKind> {
    match header.rsplit('.').next()? {
        "dependencies" => Some(DependencyKind::Normal),
        "dev-dependencies" => Some(DependencyKind::Development),
        "build-dependencies" => Some(DependencyKind::Build),
        _ => None,
    }
}

/// Extract `name` from a `[dependencies.name]` style header.
fn dependency_subtable(header: &str) -> Option<(DependencyKind, &str)> {
    let (prefix, name) = header.rsplit_once('.')?;
    dependency_table_kind(prefix).map(|kind| (kind, name.trim_matches('"')))
}

/// The package name a crate manifest declares.
///
/// A second, minimal reader: `shared` has one and does not publish it, and this gate needs a package name for each crate in the graph that `shared::core_crates` deliberately does not yield.
fn package_name(manifest: &str) -> Option<&str> {
    let mut inside_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            inside_package = header.trim() == "package";
            continue;
        }
        if inside_package
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "name"
        {
            return value.split('"').nth(1);
        }
    }
    None
}

/// Find the first floating-point type named in `code`, as a whole token.
fn float_token(code: &str) -> Option<&'static str> {
    code.split(|character: char| !character.is_alphanumeric() && character != '_')
        .find_map(|token| match token {
            "f32" => Some("f32"),
            "f64" => Some("f64"),
            _ => None,
        })
}

/// Find the first floating-point literal written in `code`.
///
/// The other half of ADR 0005, and the half no other tool holds: `let r = 0.5; r * 2.0;` names neither `f32` nor `f64`, so inference alone makes it floating point and every name-based check passes it.
/// Reads the literal grammar rather than searching for a dot,
/// so `self.0` is a tuple field, `0..10` is a range, `0x1f` is an integer, and `1e5` and `1f32` are floats even though neither writes one.
fn float_literal(code: &str) -> Option<String> {
    let text: Vec<char> = code.chars().collect();
    let mut index = 0;
    while let Some(&character) = text.get(index) {
        if !character.is_ascii_digit() {
            index = index.checked_add(1)?;
            continue;
        }
        if !starts_a_literal(&text, index) {
            index = run_end(&text, index, |each| each.is_alphanumeric() || each == '_');
            continue;
        }
        let (end, is_float) = numeric_literal(&text, index)?;
        if is_float {
            return text.get(index..end).map(|literal| literal.iter().collect());
        }
        index = end;
    }
    None
}

/// Whether the digit at `index` starts a numeric literal.
///
/// A digit inside an identifier does not, and neither does a tuple field: `self.0` names a field and `value.0.1` names two.
/// A digit after `..` does, because `0..1.5` is a range whose end is a float.
fn starts_a_literal(text: &[char], index: usize) -> bool {
    let Some(before) = index.checked_sub(1) else {
        return true;
    };
    match text.get(before) {
        Some(&previous) if previous.is_alphanumeric() || previous == '_' => false,
        Some('.') => matches!(
            before.checked_sub(1).and_then(|earlier| text.get(earlier)),
            Some('.')
        ),
        None | Some(_) => true,
    }
}

/// The end of the numeric literal starting at `start`, and whether it is a float.
///
/// Follows the Rust reference: a fraction whose dot is followed by neither another dot nor an identifier, an exponent with or without a fraction, and the `f32` and `f64` suffixes,
/// which make a literal floating point without writing a dot.
fn numeric_literal(text: &[char], start: usize) -> Option<(usize, bool)> {
    let after_prefix = start.checked_add(2)?;
    if text.get(start) == Some(&'0')
        && matches!(text.get(start.checked_add(1)?), Some('x' | 'o' | 'b'))
    {
        return Some((
            run_end(text, after_prefix, |character| {
                character.is_ascii_alphanumeric() || character == '_'
            }),
            false,
        ));
    }

    let mut end = run_end(text, start, is_digit_part);
    let mut float = false;

    if text.get(end) == Some(&'.') {
        let next = text.get(end.checked_add(1)?).copied();
        let continues_something_else =
            matches!(next, Some('.' | '_')) || next.is_some_and(char::is_alphabetic);
        if !continues_something_else {
            float = true;
            end = run_end(text, end.checked_add(1)?, is_digit_part);
        }
    }

    if matches!(text.get(end), Some('e' | 'E')) {
        let signed = matches!(text.get(end.checked_add(1)?), Some('+' | '-'));
        let digits = if signed {
            end.checked_add(2)?
        } else {
            end.checked_add(1)?
        };
        if text.get(digits).is_some_and(char::is_ascii_digit) {
            float = true;
            end = run_end(text, digits, is_digit_part);
        }
    }

    let suffix_end = run_end(text, end, |character| {
        character.is_ascii_alphanumeric() || character == '_'
    });
    let suffix: String = text
        .get(end..suffix_end)
        .unwrap_or_default()
        .iter()
        .collect();
    Some((suffix_end, float || suffix == "f32" || suffix == "f64"))
}

/// Whether a character continues the digits of a numeric literal.
const fn is_digit_part(character: char) -> bool {
    character.is_ascii_digit() || character == '_'
}

/// The index just past the run of characters satisfying `keep`, starting at `from`.
fn run_end(text: &[char], from: usize, keep: impl Fn(char) -> bool) -> usize {
    text.iter()
        .enumerate()
        .skip(from)
        .find_map(|(at, &c)| (!keep(c)).then_some(at))
        .unwrap_or(text.len())
}

/// What kind of item a public declaration introduces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Declared {
    /// A `pub struct`, whose body this repository keeps private.
    Struct,
    /// A `pub enum`, whose public variants are its own two ends.
    Enum,
}

/// How `name` is declared in `code`, if it is declared publicly there.
fn declaration_of(code: &str, name: &str) -> Option<Declared> {
    if declares(code, "pub struct", name) {
        return Some(Declared::Struct);
    }
    declares(code, "pub enum", name).then_some(Declared::Enum)
}

/// Whether `code` introduces `name` with `keyword`.
fn declares(code: &str, keyword: &str, name: &str) -> bool {
    code.match_indices(keyword).any(|(index, _)| {
        starts_a_word(code, index)
            && after(code, index, keyword).is_some_and(|rest| identifier_at(rest) == Some(name))
    })
}

/// Whether the byte at `index` begins a word rather than continuing one.
fn starts_a_word(code: &str, index: usize) -> bool {
    !code
        .get(..index)
        .and_then(|before| before.chars().next_back())
        .is_some_and(|previous| previous.is_alphanumeric() || previous == '_')
}

/// The text after `keyword` at `index`, when a word ends there.
fn after<'a>(code: &'a str, index: usize, keyword: &str) -> Option<&'a str> {
    let rest = code.get(index..)?.strip_prefix(keyword)?;
    rest.starts_with(|character: char| character.is_whitespace() || character == '<')
        .then_some(rest)
}

/// The identifier at the start of `text`, after any spacing.
fn identifier_at(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let end = text
        .char_indices()
        .find(|(_, character)| !character.is_alphanumeric() && *character != '_')
        .map_or(text.len(), |(index, _)| index);
    if end == 0 { None } else { text.get(..end) }
}

/// `text` with a leading `keyword` and the spacing after it removed.
fn strip_keyword<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(keyword)?;
    rest.starts_with(|character: char| character.is_whitespace())
        .then(|| rest.trim_start())
}

/// One public function's signature, as far as this gate reads one.
#[derive(Debug)]
struct Signature<'a> {
    /// The parameter list, without its parentheses.
    parameters: &'a str,
    /// The return type, or `None` when the function returns `()`.
    returns: Option<&'a str>,
}

impl Signature<'_> {
    /// Whether this is a named constructor, under the definition the API spine pins: an associated function returning `Self`, `Result<Self, _>` or `Option<Self>`.
    fn is_constructor(&self) -> bool {
        let Some(returns) = self.returns else {
            return false;
        };
        let compact: String = returns
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        compact == "Self" || compact == "Option<Self>" || compact.starts_with("Result<Self,")
    }

    /// Whether this reads the value it is called on: a method that answers something other than another one of itself.
    fn is_accessor(&self) -> bool {
        self.returns.is_some() && self.has_receiver() && !self.is_constructor()
    }

    /// Whether the first parameter is a receiver.
    fn has_receiver(&self) -> bool {
        let first = self.parameters.split(',').next().unwrap_or_default().trim();
        let first = first.strip_prefix('&').map_or(first, str::trim_start);
        let first = strip_lifetime(first);
        let first = strip_keyword(first, "mut").unwrap_or(first);
        identifier_at(first) == Some("self")
    }
}

/// `text` with a leading `'lifetime` and the spacing after it removed, if it has one.
fn strip_lifetime(text: &str) -> &str {
    let Some(rest) = text.strip_prefix('\'') else {
        return text;
    };
    let Some(name) = identifier_at(rest) else {
        return text;
    };
    rest.get(name.len()..).map_or(text, str::trim_start)
}

/// Every public function declared in an inherent `impl` block for `type_name`.
fn inherent_public_functions<'a>(code: &'a str, type_name: &str) -> Vec<Signature<'a>> {
    let mut functions = Vec::new();
    for body in inherent_impl_bodies(code, type_name) {
        functions.extend(public_functions(body));
    }
    functions
}

/// The body of every inherent `impl` block for `type_name`.
///
/// Trait implementations are not inherent and declare nothing public of their own, so an `impl <Trait> for <Type>` is skipped.
fn inherent_impl_bodies<'a>(code: &'a str, type_name: &str) -> Vec<&'a str> {
    let mut bodies = Vec::new();
    for (index, _) in code.match_indices("impl") {
        if !starts_a_word(code, index) {
            continue;
        }
        let Some(rest) = after(code, index, "impl") else {
            continue;
        };
        let Some(open) = rest.find('{') else {
            continue;
        };
        let Some(header) = rest.get(..open) else {
            continue;
        };
        if header.contains(" for ") || impl_self_type(header) != Some(type_name) {
            continue;
        }
        if let Some(body) = rest
            .get(open..)
            .and_then(|tail| tail.strip_prefix('{'))
            .and_then(balanced_brace_body)
        {
            bodies.push(body);
        }
    }
    bodies
}

/// The name of the type an `impl` header implements.
fn impl_self_type(header: &str) -> Option<&str> {
    identifier_at(skip_generics(header.trim_start())?)
}

/// `text` with a leading balanced `<...>` removed, if it has one.
///
/// A `>` closing a `->` inside the generics closes nothing, which is why the previous character is looked at.
fn skip_generics(text: &str) -> Option<&str> {
    if !text.starts_with('<') {
        return Some(text);
    }
    let mut depth = 0_usize;
    let mut previous = ' ';
    for (index, character) in text.char_indices() {
        match character {
            '<' => depth = depth.checked_add(1)?,
            '>' if previous != '-' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return text.get(index.checked_add(1)?..);
                }
            },
            _ => {},
        }
        previous = character;
    }
    None
}

/// The text a `{` opens, up to its matching `}`.
fn balanced_brace_body(text: &str) -> Option<&str> {
    let mut depth = 1_usize;
    for (index, character) in text.char_indices() {
        match character {
            '{' => depth = depth.checked_add(1)?,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return text.get(..index);
                }
            },
            _ => {},
        }
    }
    None
}

/// Every public function declared directly in an `impl` body.
fn public_functions(body: &str) -> Vec<Signature<'_>> {
    let mut found = Vec::new();
    for (index, _) in body.match_indices("pub") {
        if !starts_a_word(body, index) {
            continue;
        }
        let Some(rest) = body.get(index..).and_then(|tail| tail.strip_prefix("pub")) else {
            continue;
        };
        if let Some(signature) = after_fn_keyword(rest).and_then(signature_of) {
            found.push(signature);
        }
    }
    found
}

/// Modifiers that may sit between `pub` and `fn`.
const FUNCTION_MODIFIERS: &[&str] = &["const", "unsafe", "async", "extern", "default"];

/// The text just after the `fn` keyword of a public function whose `pub` ends where `text` begins.
///
/// `pub(crate)` is not public and `public` is not `pub`, so both answer `None`.
fn after_fn_keyword(text: &str) -> Option<&str> {
    if text.starts_with(|character: char| {
        character.is_alphanumeric() || character == '_' || character == '('
    }) {
        return None;
    }
    let mut rest = text.trim_start();
    for _ in 0..FUNCTION_MODIFIERS.len() {
        if let Some(after) = strip_keyword(rest, "fn") {
            return Some(after);
        }
        let stripped = FUNCTION_MODIFIERS
            .iter()
            .find_map(|modifier| strip_keyword(rest, modifier))?;
        rest = stripped;
    }
    strip_keyword(rest, "fn")
}

/// Read a signature from the text just after a `fn` keyword.
fn signature_of(text: &str) -> Option<Signature<'_>> {
    let open = text.find('(')?;
    let inside = text.get(open.checked_add(1)?..)?;
    let close = balanced_paren_end(inside)?;
    let parameters = inside.get(..close)?;
    let tail = inside.get(close.checked_add(1)?..)?;
    let tail = tail
        .find(['{', ';'])
        .and_then(|end| tail.get(..end))
        .unwrap_or(tail);
    let returns = tail
        .split_once("->")
        .map(|(_, returned)| returned.split(" where ").next().unwrap_or(returned).trim());
    Some(Signature {
        parameters,
        returns,
    })
}

/// The offset of the `)` closing a `(` that opened just before `text`.
fn balanced_paren_end(text: &str) -> Option<usize> {
    let mut depth = 1_usize;
    for (index, character) in text.char_indices() {
        match character {
            '(' => depth = depth.checked_add(1)?,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            },
            _ => {},
        }
    }
    None
}

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
mod tests {
    use super::{
        CRATE_GRAPH, DependencyKind, GRAPH_HEADING, SEAM, SEAM_OWNER, SeamType, Sources,
        backticked, check_kani, check_published_graph, check_row, check_seam_type, declaration_of,
        declared_dependencies, dependency_subtable, dependency_table_kind, float_literal,
        float_token, names_kani, package_name, published_graph,
    };
    use crate::syntax::fixture_code as code_only;
    use crate::write::Scratch;

    /// A spine holding a crate-graph table of exactly `rows`, between two other sections.
    fn spine(rows: &[(&str, &[&str])]) -> String {
        let table: Vec<String> = rows
            .iter()
            .map(|(crate_name, permitted)| {
                let permitted = if permitted.is_empty() {
                    "nothing".to_owned()
                } else {
                    permitted
                        .iter()
                        .map(|name| format!("`{name}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                format!("| `{crate_name}` | {permitted} |")
            })
            .collect();
        format!(
            "## Core\n\n| `not` | `a row` |\n\n{GRAPH_HEADING}\n\n| Crate | May depend on |\n|---|---|\n{table}\n\n## Compatibility\n\n| `after` | `the table` |\n",
            table = table.join("\n")
        )
    }

    /// The spine's table as the gate's own graph would write it.
    fn faithful() -> Vec<(&'static str, &'static [&'static str])> {
        CRATE_GRAPH
            .iter()
            .map(|row| (row.crate_name, row.may_depend_on))
            .collect()
    }

    /// What the published-graph check reports about `text`.
    fn published_findings(text: &str) -> Vec<String> {
        let mut violations = Vec::new();
        check_published_graph(text, &mut violations);
        violations
    }

    /// One crate's fixture code, in the shape the seam check reads.
    fn workspace<'a>(crate_name: &'a str, code: &str) -> Vec<(&'a str, String)> {
        vec![(crate_name, code.to_owned())]
    }

    /// The seam type of that name, so a test names what it is about.
    fn seam(name: &'static str) -> SeamType {
        SeamType {
            name,
            producer: "fixture-producer",
            consumer: "fixture-consumer",
            milestone: "M0",
        }
    }

    fn runner_findings(files: &[(&str, &str)]) -> Vec<String> {
        let scratch = Scratch::exclusive("purity-runner", || Ok(())).expect("a scratch crate");
        for (name, contents) in files {
            crate::write::file(&scratch.path().join(name), contents.as_bytes())
                .expect("runner source");
        }
        let mut violations = Vec::new();
        super::check_runner(scratch.path(), &mut violations).expect("the fixture reads");
        violations
    }

    #[test]
    fn a_runner_check_preserves_another_live_fixture() {
        let active = Scratch::new("purity-runner", &[("runner.rs", "mod active;")])
            .expect("live runner fixture");
        let path = active.path().join("runner.rs");
        let findings = runner_findings(&[]);
        assert!(findings.iter().any(|line| line.contains("runner.rs")));
        assert!(path.try_exists().expect("inspect live runner"));
        assert_eq!(
            std::fs::read_to_string(path).expect("read live runner"),
            "mod active;"
        );
    }

    #[test]
    fn only_the_sample_engine_can_name_layout_types() {
        let mut files = [
            ("main.rs", "mod runner;"),
            ("runner.rs", "use jlreq_core_helper::row;"),
            ("validation.rs", "// use jlreq_core::PageGrid;\nmod reader;"),
            ("protocol/mod.rs", "const NAME: &str = \"jlreq_core\";"),
            ("sample_engine.rs", "use jlreq_core::PageGrid;"),
            ("sample_engine/protocol.rs", "use jlreq_core::WritingMode;"),
            ("footnotes.rs", "use jlreq_core::PageGrid;"),
            ("footnotes/tables.rs", "use jlreq_core::PageTable;"),
            ("runner/suite.rs", "fn parse() {}"),
        ];
        assert_eq!(runner_findings(&files), Vec::<String>::new());
        for (path, code) in [
            ("runner/suite.rs", "use jlreq_core as layout;"),
            (
                "protocol/page.rs",
                "fn grid() { jlreq_core::PageGrid::new(em, counts); }",
            ),
            ("validation/notes.rs", "type Line = ::r#jlreq_core::Line;"),
            ("footnotes_report.rs", "extern crate jlreq_core as layout;"),
            ("sample_engine_copy.rs", "convert!(jlreq_core);"),
        ] {
            *files.last_mut().expect("a runner fixture") = (path, code);
            let findings = runner_findings(&files);
            assert_eq!(findings.len(), 1, "{path}");
            assert!(findings.iter().any(|line| line.contains(path)));
        }
    }

    #[test]
    fn the_runner_distinguishes_redirects_from_names_in_arrays_and_conditions() {
        let findings = |source| {
            runner_findings(&[
                ("main.rs", source),
                ("runner.rs", "mod suite;"),
                ("validation.rs", "fn validate() {}"),
                ("protocol/mod.rs", "struct Value;"),
                ("sample_engine/adapter.rs", "pub use jlreq_core::PageGrid;"),
            ])
            .len()
        };
        let cases = [
            "fn collect(path: u8) { let paths = [path]; }",
            "#[cfg_attr(path = \"x\", doc = \"path\")] mod adapter;",
            "#[cfg_attr(all(), path = \"sample_engine/adapter.rs\")] mod adapter;",
            "#[cfg_attr(test, doc = \"other\", cfg_attr(unix, r#path = \"sample_engine/adapter.rs\"))] mod adapter;",
            "macro_rules! m { () => { #[cfg_attr(test, path = \"sample_engine/adapter.rs\")] mod adapter; } }",
        ];
        assert_eq!(cases.map(findings), [0, 0, 1, 1, 1]);
    }

    #[test]
    fn the_runner_reports_a_short_redirect_after_a_longer_source() {
        let executable = std::env::current_exe().expect("current test executable");
        let output = crate::process::command(executable.as_os_str(), &[])
            .args([
                "--ignored",
                "--exact",
                "purity::tests::redirect_after_a_longer_source",
            ])
            .output()
            .expect("run the scanner with a fresh source map");
        let report = String::from_utf8(output.stdout).expect("UTF-8 test report");
        assert_eq!(output.status.code(), Some(0), "{report}");
        assert!(report.contains("1 passed; 0 failed"), "{report}");
    }

    #[test]
    #[ignore = "The parent checks that the scanner exits normally with a fresh source map."]
    fn redirect_after_a_longer_source() {
        let main = format!(
            "mod protocol; mod runner;\n{}fn main() {{}}",
            "\n".repeat(128)
        );
        for short in [
            "#[path = \"x.rs\"] mod x;",
            "#[cfg_attr(all(), path = \"x.rs\")] mod x;",
        ] {
            let findings = runner_findings(&[
                ("main.rs", &main),
                ("protocol/mod.rs", short),
                ("runner.rs", "mod suite;"),
                ("validation.rs", "fn validate() {}"),
            ]);
            assert_eq!(findings.len(), 1);
            assert!(findings.iter().any(|line| line.contains("protocol/mod.rs")));
        }
    }

    #[test]
    fn the_runner_check_requires_its_sources_and_excludes_the_sample_modules() {
        let mut required = [
            ("main.rs", "mod runner; fn footnotes() {}"),
            ("runner.rs", "mod suite;"),
            ("validation.rs", "fn validate() {}"),
            ("protocol/mod.rs", "struct Value;"),
        ];
        assert_eq!(runner_findings(&[]).len(), required.len());
        for (index, (name, _)) in required.iter().enumerate() {
            let incomplete = required
                .iter()
                .enumerate()
                .filter_map(|(slot, pair)| (slot != index).then_some(*pair))
                .collect::<Vec<_>>();
            let findings = runner_findings(&incomplete);
            assert!(findings.iter().any(|line| line.contains(name)), "{name}");
        }
        assert_eq!(runner_findings(&required), Vec::<String>::new());
        for source in [
            "// mod runner;",
            "mod footnotes;",
            "pub(crate) mod r#sample_engine;",
            "#[path = \"footnotes.rs\"] mod local;",
            "include!(\"sample_engine/protocol.rs\");",
        ] {
            required.first_mut().expect("an entry point").1 = source;
            let findings = runner_findings(&required);
            assert!(
                findings.iter().any(|line| line.contains("main.rs")),
                "{source}"
            );
        }
    }

    /// What the Kani rule reports about a crate whose `src` holds `files`.
    fn kani_findings(files: &[(&str, &str)]) -> Vec<String> {
        let scratch = Scratch::new("purity-kani", files).expect("a scratch crate");
        let sources = Sources {
            crate_name: "fixture".to_owned(),
            files: files
                .iter()
                .map(|(name, source)| ((*name).to_owned(), code_only(source)))
                .collect(),
        };
        let mut violations = Vec::new();
        check_kani(scratch.path(), &sources, &mut violations).expect("the fixture reads");
        violations
    }

    #[test]
    fn a_kani_path_is_a_whole_word_followed_by_a_path_separator() {
        assert!(names_kani("#[kani::proof]"));
        assert!(names_kani("let x: u8 = kani :: any();"));
        assert!(!names_kani(
            "#[cfg(kani)]\nmod kani_laws;\nuse super::kani_laws::x;"
        ));
        assert!(!names_kani("let mykani::x = 1;"));
        assert!(!names_kani(&code_only(
            "// kani::proof\nlet s = \"kani::any\";"
        )));
    }

    #[test]
    fn the_core_names_kani_only_in_a_harness_module_declared_under_cfg_kani() {
        let declared = [
            ("lib.rs", "#![no_std]\nmod model;\n"),
            ("model.rs", "#[cfg(kani)]\nmod kani_laws;\n"),
            ("model/kani_laws.rs", "#[kani::proof]\nfn f() {}\n"),
        ];
        assert_eq!(kani_findings(&declared), Vec::<String>::new());

        let at_the_root = [
            ("lib.rs", "#![no_std]\n#[cfg(kani)]\nmod kani_laws;\n"),
            ("kani_laws.rs", "#[kani::proof]\nfn f() {}\n"),
        ];
        assert_eq!(kani_findings(&at_the_root), Vec::<String>::new());

        let compiled_everywhere = [
            ("lib.rs", "#![no_std]\nmod model;\n"),
            ("model.rs", "mod kani_laws;\n"),
            ("model/kani_laws.rs", "#[kani::proof]\nfn f() {}\n"),
        ];
        {
            let findings = kani_findings(&compiled_everywhere);
            assert!(
                findings
                    .iter()
                    .any(|finding| finding.contains("otherwise than")),
                "{findings:?}"
            );
        }

        {
            let orphaned = [
                ("lib.rs", "#![no_std]\n"),
                ("a/kani_laws.rs", "fn f() {}\n"),
            ];
            let findings = kani_findings(&orphaned);
            assert!(
                findings
                    .iter()
                    .any(|finding| finding.contains("no parent module file")),
                "{findings:?}"
            );
        }

        {
            let stray = [(
                "lib.rs",
                "#![no_std]\n#[cfg(kani)]\nmod proofs {\n    #[kani::proof]\n    fn f() {}\n}\n",
            )];
            let findings = kani_findings(&stray);
            assert!(
                findings
                    .iter()
                    .any(|finding| finding.contains("lib.rs writes a `kani::` path outside")),
                "{findings:?}"
            );
        }
    }

    #[test]
    fn reads_dependencies_from_a_plain_table() {
        let manifest = "[package]\nname = \"x\"\n\n[dependencies]\nserde = \"1\"\nlog = { version = \"0.4\" }\n";
        let names = declared_dependencies(manifest);
        assert!(
            names.iter().any(|dependency| dependency.name == "serde"
                && dependency.kind == DependencyKind::Normal)
        );
        assert!(names.iter().any(
            |dependency| dependency.name == "log" && dependency.kind == DependencyKind::Normal
        ));
        assert!(
            !names.iter().any(|dependency| dependency.name == "name"),
            "package keys are not dependencies"
        );
    }

    #[test]
    fn reads_dependencies_from_a_subtable_header() {
        let names = declared_dependencies("[dependencies.serde]\nversion = \"1\"\n");
        assert!(
            names.iter().any(|dependency| dependency.name == "serde"
                && dependency.kind == DependencyKind::Normal)
        );
        assert!(
            !names.iter().any(|dependency| dependency.name == "version"),
            "keys inside a dependency subtable describe it, they are not further dependencies"
        );
    }

    #[test]
    fn treats_dev_build_and_target_dependencies_as_dependencies() {
        assert_eq!(
            dependency_table_kind("dev-dependencies"),
            Some(DependencyKind::Development)
        );
        assert_eq!(
            dependency_table_kind("build-dependencies"),
            Some(DependencyKind::Build)
        );
        assert_eq!(
            dependency_table_kind("target.'cfg(windows)'.dependencies"),
            Some(DependencyKind::Normal)
        );
        assert_eq!(dependency_table_kind("package"), None);
        assert_eq!(dependency_table_kind("lints.clippy"), None);
    }

    #[test]
    fn names_a_dependency_subtable_only_under_a_dependency_table() {
        assert_eq!(
            dependency_subtable("dependencies.serde"),
            Some((DependencyKind::Normal, "serde"))
        );
        assert_eq!(
            dependency_subtable("target.'cfg(windows)'.dependencies"),
            None,
            "this is a dependency table, not a single dependency"
        );
        assert_eq!(dependency_subtable("workspace.package"), None);
    }

    #[test]
    fn an_empty_manifest_declares_nothing() {
        assert!(declared_dependencies("").is_empty());
        assert!(declared_dependencies("[dependencies]\n").is_empty());
    }

    #[test]
    fn finds_floating_point_types_as_whole_tokens() {
        assert_eq!(float_token("let advance: f32 = 0;"), Some("f32"));
        assert_eq!(float_token("value as f64"), Some("f64"));
        assert_eq!(float_token("let buf32 = 0; let f6 = 0;"), None);
        assert_eq!(float_token("struct Cf32;"), None);
    }

    #[test]
    fn literal_prefixes_are_not_identifiers_and_code_keeps_its_byte_offsets() {
        let source =
            "b'x' br#\"/*\"# c\"a\" cr#\"//\"# \"日本語\"\n/** 文 */ pub fn visible<'a>() {}";
        let code = code_only(source);
        assert_eq!(code.split_whitespace().next(), Some("pub"));
        assert_eq!(code.find("visible"), source.find("visible"));
        assert_eq!(code.lines().count(), source.lines().count());
        assert!(code.contains("visible<'a>"));
    }

    #[test]
    fn prose_mentioning_a_forbidden_token_is_not_a_violation() {
        let source = "//! Callers converting from an f64 pipeline convert once.\nlet em: i32 = 0;";
        assert_eq!(float_token(&code_only(source)), None);
    }

    #[test]
    fn code_before_a_trailing_comment_is_still_checked() {
        let source = "let advance: f64 = 0; // measured upstream";
        assert_eq!(float_token(&code_only(source)), Some("f64"));
    }

    #[test]
    fn the_no_std_attribute_is_recognized_only_as_a_whole_line() {
        assert!(
            code_only("#![no_std]\n")
                .lines()
                .any(|line| line.trim() == "#![no_std]")
        );
        assert!(
            !code_only("//! mentions #![no_std] in prose\n")
                .lines()
                .any(|line| line.trim() == "#![no_std]"),
            "a doc comment describing the attribute does not apply it"
        );
        assert!(
            !code_only("/*\n#![no_std]\n*/\n")
                .lines()
                .any(|line| line.trim() == "#![no_std]"),
            "a block comment quoting the attribute does not apply it either"
        );
    }

    #[test]
    fn a_crate_may_declare_only_what_its_row_permits() {
        let mut violations = Vec::new();
        check_row("jlreq-core", "[dependencies]\n", &mut violations);
        assert!(violations.is_empty(), "found {violations:?}");
    }

    #[test]
    fn the_unified_products_have_explicit_dependency_rows() {
        let core = CRATE_GRAPH
            .iter()
            .find(|row| row.crate_name == "jlreq-core")
            .expect("the dependency-free core has a graph row");
        assert!(
            core.may_depend_on.is_empty(),
            "the no_std core has no external dependencies"
        );

        let facade = CRATE_GRAPH
            .iter()
            .find(|row| row.crate_name == "jlreq")
            .expect("the high-level facade has a graph row");
        assert!(facade.may_depend_on.contains(&"jlreq-core"));
        assert!(facade.may_depend_on.contains(&"harfrust"));
        assert!(facade.may_depend_on.contains(&"icu_segmenter"));
        assert!(facade.may_depend_on.contains(&"unicode-bidi"));

        let runner = CRATE_GRAPH
            .iter()
            .find(|row| row.crate_name == "jlreq-conformance")
            .expect("the binary-only conformance product has a graph row");
        assert!(runner.may_depend_on.contains(&"jlreq-core"));
        assert!(runner.may_depend_on.contains(&"serde_json"));
        assert!(runner.may_depend_on.contains(&"harfrust"));
        assert!(runner.may_depend_on.contains(&"icu_segmenter"));
    }

    #[test]
    fn a_dependency_the_row_omits_is_a_violation_even_when_it_is_core() {
        let mut violations = Vec::new();
        check_row(
            "jlreq-core",
            "[dependencies]\nserde = \"1\"\n",
            &mut violations,
        );
        assert_eq!(violations.len(), 1, "found {violations:?}");
        assert!(
            violations[0].contains("serde"),
            "the message names the edge: {violations:?}"
        );
    }

    #[test]
    fn neither_seam_crate_may_reach_the_other() {
        let mut violations = Vec::new();
        check_row(
            "jlreq-inline",
            "[dependencies]\njlreq-line = \"0\"\n",
            &mut violations,
        );
        check_row(
            "jlreq-line",
            "[dev-dependencies]\njlreq-inline = \"0\"\n",
            &mut violations,
        );
        assert_eq!(
            violations.len(),
            2,
            "§3.4.3 forbids one edge and §3.3.8 rule 3 the other: {violations:?}"
        );
    }

    #[test]
    fn xtask_may_declare_only_its_named_dependencies() {
        let reader = "[dependencies]\nproc-macro2 = { version = \"=1.0.107\", features = [\n  \"span-locations\",\n] }\nsha2 = \"=0.11.0\"\nsyn = { version = \"=3.0.3\" }\n";
        let mut violations = Vec::new();
        check_row("xtask", reader, &mut violations);
        assert!(violations.is_empty(), "found {violations:?}");

        check_row(
            "xtask",
            &format!("{reader}\n[dev-dependencies]\nquote = \"1\"\n"),
            &mut violations,
        );
        assert!(violations.is_empty(), "found {violations:?}");
    }

    #[test]
    fn xtask_quote_is_allowed_only_in_development_tables() {
        for (header, declaration, allowed) in [
            ("dependencies", "quote = \"1\"", false),
            ("build-dependencies", "quote = \"1\"", false),
            ("dev-dependencies", "quote = \"1\"", true),
            ("dependencies.quote", "version = \"1\"", false),
            ("build-dependencies.quote", "version = \"1\"", false),
            ("dev-dependencies.quote", "version = \"1\"", true),
            ("target.'cfg(unix)'.dependencies", "quote = \"1\"", false),
            (
                "target.'cfg(unix)'.build-dependencies",
                "quote = \"1\"",
                false,
            ),
            ("target.'cfg(unix)'.dev-dependencies", "quote = \"1\"", true),
            (
                "target.'cfg(unix)'.dependencies.quote",
                "version = \"1\"",
                false,
            ),
            (
                "target.'cfg(unix)'.build-dependencies.quote",
                "version = \"1\"",
                false,
            ),
            (
                "target.'cfg(unix)'.dev-dependencies.quote",
                "version = \"1\"",
                true,
            ),
        ] {
            let mut violations = Vec::new();
            check_row(
                "xtask",
                &format!("[{header}]\n{declaration}\n"),
                &mut violations,
            );
            assert_eq!(violations.is_empty(), allowed, "{header}: {violations:?}");
            if !allowed {
                assert_eq!(violations.len(), 1, "{header}: {violations:?}");
                assert!(violations.iter().all(|finding| {
                    finding.contains("`quote`") && finding.contains("`proc-macro2`, `sha2`, `syn`")
                }));
            }
        }
    }

    #[test]
    fn development_quote_does_not_grant_another_name_or_crate() {
        for name in ["serde", "quote-extra"] {
            let mut violations = Vec::new();
            check_row(
                "xtask",
                &format!("[dev-dependencies]\n{name} = \"1\"\n"),
                &mut violations,
            );
            assert_eq!(violations.len(), 1, "{name}: {violations:?}");
        }
        for crate_name in ["jlreq-core", "jlreq", "jlreq-conformance"] {
            let mut violations = Vec::new();
            check_row(
                crate_name,
                "[dev-dependencies]\nquote = \"1\"\n",
                &mut violations,
            );
            assert_eq!(violations.len(), 1, "{crate_name}: {violations:?}");
        }
    }

    #[test]
    fn development_quote_does_not_hide_a_production_quote_declaration() {
        for manifest in [
            "[dependencies]\nquote = \"1\"\n[dev-dependencies]\nquote = \"1\"\n",
            "[dev-dependencies]\nquote = \"1\"\n[dependencies]\nquote = \"1\"\n",
            "[build-dependencies]\nquote = \"1\"\n[dev-dependencies]\nquote = \"1\"\n",
            "[dev-dependencies]\nquote = \"1\"\n[build-dependencies]\nquote = \"1\"\n",
        ] {
            let mut violations = Vec::new();
            check_row("xtask", manifest, &mut violations);
            assert_eq!(violations.len(), 1, "found {violations:?}");
        }
    }

    #[test]
    fn the_published_table_is_read_row_for_row_and_nothing_outside_its_section() {
        let mut violations = Vec::new();
        let rows = published_graph(&spine(&[("a", &[]), ("b", &["a", "c"])]), &mut violations);
        assert_eq!(
            rows,
            [
                ("a".to_owned(), Vec::<String>::new()),
                ("b".to_owned(), vec!["a".to_owned(), "c".to_owned()]),
            ]
        );
        assert!(
            published_graph("| `a` | `b` |\n", &mut violations).is_empty(),
            "no heading, no table"
        );
        assert!(violations.is_empty(), "{violations:?}");

        let aligned = spine(&[("a", &[])]).replace("|---|---|", "| :--- | ---: |");
        assert_eq!(
            published_graph(&aligned, &mut violations),
            [("a".to_owned(), Vec::<String>::new())]
        );
        assert!(
            violations.is_empty(),
            "an aligned separator is a separator: {violations:?}"
        );
    }

    #[test]
    fn a_published_row_written_any_other_way_is_a_violation_rather_than_passed_over() {
        let faithful = spine(&faithful());
        let row = "| `xtask` | `proc-macro2`, `sha2`, `syn` |";
        assert!(
            faithful.contains(row),
            "the fixture writes the xtask row as {row}"
        );
        let with_row = |written: &str| published_findings(&faithful.replace(row, written));

        {
            let found = with_row("| `xtask` | `proc-macro2`, `sha2`, `syn`, quote |");
            assert_eq!(found.len(), 1, "a third crate out of backticks: {found:?}");
            assert!(
                found[0].contains("row for `xtask` lists \"quote\""),
                "{found:?}"
            );
        }

        for written in [
            "| `xtask` | `proc-macro2` `sha2` `syn` |",
            "| `xtask` | `proc-macro2`, `sha2`, `syn`, |",
            "| `xtask` | `proc-macro2`, `sha2`, `syn`, nothing |",
        ] {
            let found = with_row(written);
            assert!(
                found
                    .iter()
                    .any(|finding| finding.contains("not one backticked crate name")),
                "{written}: {found:?}"
            );
        }
        assert!(
            !with_row("| `xtask` | |").is_empty(),
            "an empty cell is not the word `nothing`"
        );

        {
            let found = published_findings(
                &faithful.replace(row, &format!("{row}\n| jlreq-page | nothing |")),
            );
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(
                found[0].contains("does not name its crate as one backticked name"),
                "a crate out of backticks is not a line to pass over: {found:?}"
            );
        }

        {
            let found = with_row("| `xtask` | `proc-macro2`, `sha2`, `syn` | `quote` |");
            assert!(
                found
                    .iter()
                    .any(|finding| finding.contains("has 3 cells, and a row has two")),
                "{found:?}"
            );
        }
    }

    #[test]
    fn a_published_table_that_is_the_enforced_graph_holds() {
        assert!(
            published_findings(&spine(&faithful())).is_empty(),
            "{:?}",
            published_findings(&spine(&faithful()))
        );
        let mut reordered = faithful();
        reordered.reverse();
        assert!(
            published_findings(&spine(&reordered)).is_empty(),
            "row order is free"
        );
    }

    #[test]
    fn a_published_table_is_held_to_the_enforced_graph_in_both_directions() {
        assert_eq!(published_findings("# No table here\n").len(), 1);

        {
            let mut missing = faithful();
            missing.retain(|(crate_name, _)| *crate_name != "xtask");
            let found = published_findings(&spine(&missing));
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].contains("no row for `xtask`"), "{found:?}");
        }

        {
            let mut extra = faithful();
            extra.push(("jlreq-page", &[]));
            let found = published_findings(&spine(&extra));
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].contains("a row for `jlreq-page`"), "{found:?}");
        }

        {
            let widened = faithful()
                .into_iter()
                .map(|(crate_name, permitted)| {
                    if crate_name == "xtask" {
                        (crate_name, &["proc-macro2", "quote", "sha2", "syn"][..])
                    } else {
                        (crate_name, permitted)
                    }
                })
                .collect::<Vec<_>>();
            let found = published_findings(&spine(&widened));
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(
                found[0].contains("`proc-macro2`, `quote`, `sha2`, `syn`")
                    && found[0].contains("permits `proc-macro2`, `sha2`, `syn`"),
                "{found:?}"
            );
        }

        {
            let mut repeated = faithful();
            repeated.push(("xtask", &["proc-macro2", "sha2", "syn"]));
            let found = published_findings(&spine(&repeated));
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].contains("more than one row"), "{found:?}");
        }
    }

    #[test]
    fn a_cell_names_a_crate_only_when_it_is_one_backticked_name() {
        assert_eq!(backticked(" `syn` "), Some("syn"));
        assert_eq!(backticked("syn"), None);
        assert_eq!(backticked("``"), None);
        assert_eq!(backticked("`a` `b`"), None);
        assert_eq!(backticked("nothing"), None);
    }

    #[test]
    fn a_crate_the_graph_does_not_describe_is_a_violation() {
        let mut violations = Vec::new();
        check_row("jlreq-page", "[dependencies]\n", &mut violations);
        assert_eq!(violations.len(), 1, "found {violations:?}");
        assert!(
            violations[0].contains("stale"),
            "a member without a row means the table rotted: {violations:?}"
        );
    }

    #[test]
    fn the_crate_graph_is_ordered_and_closed() {
        let mut earlier = Vec::new();
        for row in CRATE_GRAPH {
            for permitted in row.may_depend_on {
                if !CRATE_GRAPH
                    .iter()
                    .any(|candidate| candidate.crate_name == *permitted)
                {
                    continue;
                }
                assert!(
                    earlier.contains(permitted),
                    "{crate_name} may depend on {permitted}, which is not a crate the graph \
                     already described; the graph must stay acyclic and in dependency order",
                    crate_name = row.crate_name
                );
            }
            earlier.push(row.crate_name);
        }
    }

    #[test]
    fn the_seam_is_owned_by_one_crate_and_named_by_two() {
        for seam in SEAM {
            assert_ne!(seam.producer, seam.consumer, "a seam has two ends");
            for end in [seam.producer, seam.consumer] {
                assert!(
                    CRATE_GRAPH.iter().any(|row| row.crate_name == end),
                    "{end} is not a crate the graph describes"
                );
                assert_ne!(
                    end, SEAM_OWNER,
                    "the owner of a seam type is not an end of it"
                );
            }
        }
    }

    #[test]
    fn the_retired_inter_crate_seam_roster_is_empty() {
        let mut violations = Vec::new();
        let mut notes = Vec::new();
        let code = workspace(SEAM_OWNER, "pub struct Something;");
        for seam in SEAM {
            check_seam_type(seam, &code, &mut violations, &mut notes);
        }
        assert_eq!(
            violations.len() + notes.len(),
            SEAM.len(),
            "the absent case is the one this check exists for, so it is never silent:              {violations:?} {notes:?}"
        );
        assert!(SEAM.is_empty());
        assert_eq!(violations, Vec::<String>::new());
        assert_eq!(notes, Vec::<String>::new());
    }

    #[test]
    fn a_seam_type_not_due_yet_is_reported_without_failing() {
        let later = SeamType {
            name: "Ladder",
            producer: "jlreq-inline",
            consumer: "jlreq-line",
            milestone: "M9",
        };
        let mut violations = Vec::new();
        let mut notes = Vec::new();
        check_seam_type(
            &later,
            &workspace(SEAM_OWNER, "pub struct Something;"),
            &mut violations,
            &mut notes,
        );
        assert!(violations.is_empty(), "found {violations:?}");
        assert_eq!(notes.len(), 1, "found {notes:?}");
        assert!(notes[0].contains("M9"), "found {notes:?}");
    }

    #[test]
    fn a_seam_type_with_both_ends_is_accepted() {
        let source = "pub struct Separation { after: u32 }\n\
                      impl Separation {\n\
                      pub const fn new(after: u32) -> Self { Self { after } }\n\
                      pub const fn after(self) -> u32 { self.after }\n\
                      }\n";
        let mut violations = Vec::new();
        check_seam_type(
            &seam("Separation"),
            &workspace(SEAM_OWNER, source),
            &mut violations,
            &mut Vec::new(),
        );
        assert!(violations.is_empty(), "found {violations:?}");
    }

    #[test]
    fn a_seam_type_that_cannot_be_read_is_a_violation() {
        let source = "pub struct Separation { after: u32 }\n\
                      impl Separation {\n\
                      pub const fn new(after: u32) -> Self { Self { after } }\n\
                      const fn after(self) -> u32 { self.after }\n\
                      }\n";
        let mut violations = Vec::new();
        check_seam_type(
            &seam("Separation"),
            &workspace(SEAM_OWNER, source),
            &mut violations,
            &mut Vec::new(),
        );
        assert_eq!(violations.len(), 1, "found {violations:?}");
        assert!(
            violations[0].contains("no public accessor"),
            "found {violations:?}"
        );
    }

    #[test]
    fn a_seam_type_that_cannot_be_built_is_a_violation() {
        let source = "pub struct Separation { after: u32 }\n\
                      impl Separation {\n\
                      pub const fn after(self) -> u32 { self.after }\n\
                      }\n";
        let mut violations = Vec::new();
        check_seam_type(
            &seam("Separation"),
            &workspace(SEAM_OWNER, source),
            &mut violations,
            &mut Vec::new(),
        );
        assert_eq!(violations.len(), 1, "found {violations:?}");
        assert!(
            violations[0].contains("no public constructor"),
            "found {violations:?}"
        );
    }

    #[test]
    fn a_seam_type_declared_by_an_end_is_a_violation() {
        let source = "pub struct Segment { items: u32 }\n";
        let mut violations = Vec::new();
        check_seam_type(
            &seam("Segment"),
            &workspace("jlreq-line", source),
            &mut violations,
            &mut Vec::new(),
        );
        assert_eq!(violations.len(), 1, "found {violations:?}");
        assert!(
            violations[0].contains(SEAM_OWNER),
            "the message names the crate that owns it: {violations:?}"
        );
    }

    #[test]
    fn a_trait_implementation_supplies_neither_end() {
        let source = "pub struct Separation;\n\
                      impl Default for Separation {\n\
                      fn default() -> Self { Self }\n\
                      }\n";
        let mut violations = Vec::new();
        check_seam_type(
            &seam("Separation"),
            &workspace(SEAM_OWNER, source),
            &mut violations,
            &mut Vec::new(),
        );
        assert_eq!(
            violations.len(),
            2,
            "a trait impl declares nothing public of its own: {violations:?}"
        );
    }

    #[test]
    fn an_enum_is_its_own_two_ends() {
        let source = "pub enum Straddle { Forbidden, Permitted }\n";
        let mut violations = Vec::new();
        check_seam_type(
            &seam("Straddle"),
            &workspace(SEAM_OWNER, source),
            &mut violations,
            &mut Vec::new(),
        );
        assert!(
            violations.is_empty(),
            "public variants are readable and writable by construction: {violations:?}"
        );
    }

    #[test]
    fn a_declaration_is_read_as_a_whole_word() {
        assert!(declaration_of("pub struct Runs<'a> {}", "Runs").is_some());
        assert!(declaration_of("pub enum Straddle {}", "Straddle").is_some());
        assert_eq!(
            declaration_of("pub struct RunsError;", "Runs"),
            None,
            "a longer name is a different type"
        );
        assert_eq!(
            declaration_of("pub(crate) struct Runs;", "Runs"),
            None,
            "a crate-visible type is not a seam"
        );
    }

    #[test]
    fn finds_a_bare_floating_point_literal() {
        assert_eq!(
            float_literal("let ratio = 0.5;"),
            Some("0.5".to_owned()),
            "the measured hole: this names neither f32 nor f64"
        );
        assert_eq!(
            float_literal("let doubled = r * 2.0;"),
            Some("2.0".to_owned())
        );
        assert_eq!(float_literal("let big = 1e5;"), Some("1e5".to_owned()));
        assert_eq!(
            float_literal("let small = 2.5e-3;"),
            Some("2.5e-3".to_owned())
        );
        assert_eq!(
            float_literal("let typed = 1f32;"),
            Some("1f32".to_owned()),
            "a suffix makes a literal floating point without writing a dot"
        );
        assert_eq!(float_literal("let truncated = 1.;"), Some("1.".to_owned()));
    }

    #[test]
    fn a_tuple_field_access_is_not_a_literal() {
        assert_eq!(float_literal("self.0"), None);
        assert_eq!(float_literal("let units = self.0;"), None);
        assert_eq!(
            float_literal("let inner = value.0.1;"),
            None,
            "a tuple inside a tuple is two field accesses, not a fraction"
        );
        assert_eq!(
            float_literal("let end = 0..1.5;"),
            Some("1.5".to_owned()),
            "but a range end really is a literal, and the two dots say so"
        );
    }

    #[test]
    fn a_format_precision_is_not_a_literal() {
        assert_eq!(
            float_literal(&code_only(concat!("write!(f, \"{:", ".3}\", value)"))),
            None,
            "a precision inside a format string is not a number in the code"
        );
        assert_eq!(
            float_literal(&code_only("let text = \"0.5\";")),
            None,
            "a string literal is text"
        );
        assert_eq!(
            float_literal(&code_only("let raw = r#\"0.5\"#;")),
            None,
            "a raw string literal is text too"
        );
    }

    #[test]
    fn a_comment_is_not_a_literal() {
        assert_eq!(
            float_literal(&code_only("// half is 0.5\nlet half = 1;")),
            None
        );
        assert_eq!(float_literal(&code_only("/* 0.5 */ let half = 1;")), None);
        assert_eq!(
            float_literal(&code_only("/* /* 0.5 */ */ let half = 1;")),
            None,
            "block comments nest in Rust"
        );
        assert_eq!(
            float_literal(&code_only("/// The ratio 0.5.\npub const HALF: u8 = 1;")),
            None
        );
    }

    #[test]
    fn an_integer_is_not_a_literal_this_gate_objects_to() {
        assert_eq!(float_literal("for index in 0..10 {}"), None);
        assert_eq!(float_literal("let mask = 0x1f;"), None);
        assert_eq!(float_literal("let bits = 0b1010_1010;"), None);
        assert_eq!(float_literal("let big = 1_000_000;"), None);
        assert_eq!(float_literal("let range = 0..=9;"), None);
        assert_eq!(float_literal("let units = i32::from(2);"), None);
    }

    #[test]
    fn a_lifetime_does_not_open_a_character_literal() {
        assert_eq!(
            float_literal(&code_only("fn of<'a>(text: &'a str) { let ratio = 0.5; }")),
            Some("0.5".to_owned()),
            "reading `'a` as a character literal would have hidden everything after it"
        );
        assert_eq!(
            float_literal(&code_only("let dot = '.'; let quote = '\\'';")),
            None
        );
    }

    #[test]
    fn a_comment_marker_inside_a_string_does_not_end_the_line() {
        assert_eq!(
            float_literal(&code_only(
                "let url = \"https://example.test\";\nlet r = 0.5;"
            )),
            Some("0.5".to_owned()),
            "cutting the line at the first `//` would have hidden the literal below it"
        );
    }

    #[test]
    fn reads_a_package_name_only_from_the_package_table() {
        assert_eq!(
            package_name("[package]\nname = \"jlreq-conform\"\n"),
            Some("jlreq-conform")
        );
        assert_eq!(package_name("[lints]\nname = \"decoy\"\n"), None);
        assert_eq!(package_name(""), None);
    }
}
