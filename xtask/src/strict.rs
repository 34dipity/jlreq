// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `strict-clippy` gate: the lint regime this workspace is moving to, run in the shadow of the one it enforces.
//!
//! `xtask/strict/lints.toml` is the final lint table, written in the form `Cargo.toml`'s `[workspace.lints]` takes, followed by what the facade's and the core's crate roots add on top of it.
//! `xtask/strict/clippy.toml` is the final Clippy configuration.
//! Why the final table allows the lints it allows is written in `docs/design/strictness.md`.
//! Switching the whole regime on at once would be thousands of edits in one change, and switching it on a lint at a time by writing a suppression over every finding would bury the debt in the source.
//! So this gate lints the workspace under the final regime without enforcing it, and counts what it finds.
//!
//! The run is `cargo clippy --workspace --all-targets --all-features`, with `CLIPPY_CONF_DIR` naming `xtask/strict/` and a target directory of its own, `target/strict`.
//! Every setting of the final table goes on the command line, which reaches the workspace's crates and none of their dependencies, and `--cap-lints=warn` makes every finding a warning, so no crate stops compiling and every crate is linted.
//! A flag cannot name one crate, so a lint that only a crate root adds reaches every crate, and a finding of it counts only in a crate whose root holds it.
//!
//! Every finding is counted by file and by lint into `docs/strictness/clippy.toml`, the ledger.
//! A count may fall and never rise: a file that gains a finding its ledger does not hold fails the gate, whether the lint is new to the file or not.
//! `--bless` rewrites the ledger from what was measured, and refuses to when any lint's total over the workspace rose, so code moved from one file to another carries its findings with it and nothing else is ever recorded upward.
//! `xtask/ceilings/clippy.txt` holds the ledger's total, and the gate fails when the two disagree, so raising the ledger means raising a number in a one-line file as well.
//! `--files <path>...` lists every finding in the named files and directories instead of comparing counts, which is how a change that owns those files shows that it left none.
//!
//! A setting leaves the shadow once nothing it governs is counted any more, and the gate holds both directions of that from the ledger alone.
//! Every setting of the final regime that `Cargo.toml`, the root `clippy.toml` or a crate root does not hold yet still has debt.
//! Every setting those three hold is the final one, or one whose lint still has debt.
//! A lint's debt is its own count, a group's is the count of every lint in it, and a Clippy setting's is the count of the lints [`GOVERNED`] names for it.
//! The ledger records the groups of the final table that each counted lint belongs to, as the toolchain's lint list (`clippy-driver -W help`) gives them, so reading a group's debt needs no toolchain.
//! Rustdoc's lints are not Clippy's to report and are never counted, so the final table's rustdoc settings have to be in force already, where `just doc` holds them.
//!
//! # Reseeding the ledger for a new toolchain
//!
//! The counts, and the groups the ledger records for them, are what the toolchain `rust-toolchain.toml` pins finds.
//! A later Clippy can find more under the same tables, or move a lint from one group to another, and the gate then fails over code nobody changed: the first as a count above the ledger, the second as a group that drifted.
//! `--bless` records neither, because it never records a rise, so the change that bumps the toolchain reseeds the ledger instead of blessing it.
//! It deletes `docs/strictness/clippy.toml` and `xtask/ceilings/clippy.txt`, runs `cargo run -p xtask -- strict-clippy --bless`, which writes both afresh from what the new toolchain finds, and puts in force every setting that run lists as having no debt left.
//! A setting already in force whose lint the new toolchain finds something for fails `just lint` itself; the change fixes those findings or takes the setting out of force, and the reseed counts what it left.
//! Its commit message justifies the new total, lint by lint for every total that rose, by what the new release changed, because a reseed is the one change that raises the ceiling and only review holds it to the toolchain's reasons.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::Path;

use crate::conform::Json;
use crate::process;
use crate::shared::{self, Gate};
use crate::syntax;
use crate::write;

/// Invalid strictness data.
#[derive(Debug, PartialEq, Eq)]
struct StrictError(String);

impl From<String> for StrictError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for StrictError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl StrictError {
    fn at(line: usize, reason: impl fmt::Display) -> Self {
        Self(format!("line {line}: {reason}"))
    }
}

impl fmt::Display for StrictError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for StrictError {}

/// The name this gate is invoked by.
const NAME: &str = "strict-clippy";

/// The `strict-clippy` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: NAME,
    purpose: "no file gains a finding of the final lint regime that its ledger does not hold, and every setting with no debt left is in force",
    reference: "xtask/strict/lints.toml and docs/strictness/clippy.toml",
    run,
};

/// The final lint table.
const FINAL_TABLE: &str = "xtask/strict/lints.toml";
/// The directory holding the final Clippy configuration, which `CLIPPY_CONF_DIR` names.
const FINAL_DIRECTORY: &str = "xtask/strict";
/// The final Clippy configuration.
const FINAL_CONFIGURATION: &str = "xtask/strict/clippy.toml";
/// The manifest holding the lint table in force.
const REAL_TABLE: &str = "Cargo.toml";
/// The Clippy configuration in force.
const REAL_CONFIGURATION: &str = "clippy.toml";
/// Where the debt is counted.
const LEDGER: &str = "docs/strictness/clippy.toml";
/// Where the ledger's total is held.
const CEILING: &str = "xtask/ceilings/clippy.txt";
/// The target directory of the run, apart from every other build's.
const TARGET_DIRECTORY: &str = "target/strict";

/// The lints each setting of a Clippy configuration governs: a setting that differs between the final configuration and the one in force is owed the debt of these lints.
const GOVERNED: &[(&str, &[&str])] = &[
    (
        "cognitive-complexity-threshold",
        &["clippy::cognitive_complexity"],
    ),
    (
        "too-many-arguments-threshold",
        &["clippy::too_many_arguments"],
    ),
    ("too-many-lines-threshold", &["clippy::too_many_lines"]),
    ("type-complexity-threshold", &["clippy::type_complexity"]),
    (
        "max-fn-params-bools",
        &["clippy::fn_params_excessive_bools"],
    ),
    (
        "enum-variant-size-threshold",
        &["clippy::large_enum_variant"],
    ),
    (
        "trivial-copy-size-limit",
        &["clippy::trivially_copy_pass_by_ref"],
    ),
    (
        "pass-by-value-size-limit",
        &["clippy::large_types_passed_by_value"],
    ),
    ("doc-valid-idents", &["clippy::doc_markdown"]),
    ("allow-unwrap-in-tests", &["clippy::unwrap_used"]),
    ("allow-expect-in-tests", &["clippy::expect_used"]),
    ("allow-panic-in-tests", &["clippy::panic"]),
    (
        "allow-print-in-tests",
        &["clippy::print_stdout", "clippy::print_stderr"],
    ),
    ("allow-dbg-in-tests", &["clippy::dbg_macro"]),
    (
        "allow-indexing-slicing-in-tests",
        &["clippy::indexing_slicing"],
    ),
    ("disallowed-macros", &["clippy::disallowed_macros"]),
    ("disallowed-types", &["clippy::disallowed_types"]),
    ("disallowed-methods", &["clippy::disallowed_methods"]),
];

/// The opening lines of the ledger.
///
/// The notice tag is split across two literals so that `reuse lint` does not read it as a statement about this file.
const LEDGER_PREAMBLE: &str = concat!(
    "# SPDX-",
    "FileCopyrightText: 2026 jlreq contributors\n",
    "#\n",
    "# SPDX-",
    "License-Identifier: MIT OR Apache-2.0\n",
    "\n",
    "# What the lint regime in xtask/strict/ still finds, written by `cargo run -p xtask -- strict-clippy --bless` and checked by `cargo run -p xtask -- strict-clippy`.\n",
    "# Each table under `files` counts, lint by lint, the findings in one file; a count may fall and never rise, and xtask/ceilings/clippy.txt holds their total.\n",
    "# `groups` names, for each lint counted below, the groups of the final table that hold it, so that a group's debt is read without asking the toolchain.\n",
    "# A toolchain bump that changes what the regime finds reseeds this file and the ceiling together, as xtask/src/strict.rs says, and justifies the new total in its commit.\n",
);

/// The opening lines of the ceiling, which the total follows.
///
/// The notice tag is split for the reason [`LEDGER_PREAMBLE`]'s is.
const CEILING_PREAMBLE: &str = concat!(
    "# SPDX-",
    "FileCopyrightText: 2026 jlreq contributors\n",
    "#\n",
    "# SPDX-",
    "License-Identifier: MIT OR Apache-2.0\n",
    "#\n",
    "# The total of docs/strictness/clippy.toml, written with it by `cargo run -p xtask -- strict-clippy --bless`.\n",
    "# It may fall and never rise.\n",
);

/// What the gate was asked to do.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    /// Compare what the final regime finds with the ledger.
    Check,
    /// Rewrite the ledger from what the final regime finds.
    Bless,
    /// List every finding in these repository paths.
    Files(Vec<String>),
}

/// Lint the workspace under the final regime, then do what was asked with what it found.
fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let request = request(arguments)?;
    let root = shared::workspace_root()?;
    let tables = Tables::read(&root)?;
    let universe = universe()?;
    let unknown = unknown(&tables.final_regime, &universe);
    if !unknown.is_empty() {
        return Ok(unknown);
    }
    let prefix = root_prefix(&root);
    let found =
        diagnostics(&lint(&root, &tables.final_regime)?, &prefix).map_err(io::Error::other)?;
    let measured = Measurement::new(found, &tables.final_regime, &universe);
    if !measured.refusals.is_empty() {
        return Ok(measured.refusals);
    }
    match request {
        Request::Check => check(&tables, &measured),
        Request::Bless => bless(&root, &tables, &measured),
        Request::Files(paths) => named(&root, &prefix, &paths, &measured.findings),
    }
}

/// Read the arguments following the task name.
fn request(arguments: &[String]) -> io::Result<Request> {
    let mut bless = false;
    let mut files: Option<Vec<String>> = None;
    for argument in arguments {
        match (argument.as_str(), files.as_mut()) {
            ("--bless", _) => bless = true,
            ("--files", None) => files = Some(Vec::new()),
            (path, Some(paths)) if !path.starts_with("--") => paths.push(path.to_owned()),
            (other, _) => return Err(invalid(&format!("unknown argument `{other}`"))),
        }
    }
    match (bless, files) {
        (false, None) => Ok(Request::Check),
        (true, None) => Ok(Request::Bless),
        (false, Some(paths)) if !paths.is_empty() => Ok(Request::Files(paths)),
        (false, Some(_)) => Err(invalid("`--files` names no path")),
        (true, Some(_)) => Err(invalid(
            "`--bless` records the whole workspace and takes no `--files`",
        )),
    }
}

/// An error in what the gate was asked.
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("{NAME}: {message}"))
}

/// An error in a file the gate reads.
fn unreadable(path: &str, reason: impl fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{path}: {reason}"))
}

/// The workspace root as the prefix Cargo writes before every path under it, with forward slashes.
fn root_prefix(root: &Path) -> String {
    format!("{}/", root.display()).replace('\\', "/")
}

/// Compare the measurement with the ledger and the settings in force with the final ones.
fn check(tables: &Tables, measured: &Measurement) -> io::Result<Vec<String>> {
    let recorded = tables.ledger.as_ref().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{LEDGER} is missing; `cargo run -p xtask -- {NAME} --bless` writes it"),
        )
    })?;
    let ceiling = tables.ceiling.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{CEILING} is missing; `cargo run -p xtask -- {NAME} --bless` writes it"),
        )
    })?;
    let mut violations = ratchet(measured, recorded);
    violations.extend(drift(&measured.ledger, recorded));
    if recorded.total() != ceiling {
        violations.push(format!(
            "{LEDGER} totals {total} and {CEILING} holds {ceiling}; `--bless` writes the two together",
            total = recorded.total()
        ));
    }
    violations.extend(tables.promotions(recorded));
    println!(
        "{NAME}: {total} finding(s) of {lints} lint(s) across {files} file(s), against a ledger of {budget}",
        total = measured.ledger.total(),
        lints = measured.ledger.totals().len(),
        files = measured.ledger.files.len(),
        budget = recorded.total()
    );
    let fallen = measured.ledger.fallen(recorded);
    if fallen > 0 {
        println!("{NAME}: {fallen} count(s) fell below the ledger; `--bless` records the fall");
    }
    Ok(violations)
}

/// Rewrite the ledger and the ceiling from the measurement, unless a total rose.
fn bless(root: &Path, tables: &Tables, measured: &Measurement) -> io::Result<Vec<String>> {
    if let Some(recorded) = &tables.ledger {
        let refused = refusals(&measured.ledger, recorded, tables.ceiling);
        if !refused.is_empty() {
            return Ok(refused);
        }
    }
    let ledger = &measured.ledger;
    write::file(&root.join(LEDGER), ledger.render().as_bytes())?;
    write::file(
        &root.join(CEILING),
        format!("{CEILING_PREAMBLE}{}\n", ledger.total()).as_bytes(),
    )?;
    println!(
        "{NAME}: wrote {LEDGER} and {CEILING}: {total} finding(s) of {lints} lint(s) across {files} file(s)",
        total = ledger.total(),
        lints = ledger.totals().len(),
        files = ledger.files.len()
    );
    let mut totals: Vec<(&str, usize)> = ledger.totals().into_iter().collect();
    totals.sort_by_key(|&(lint, total)| (Reverse(total), lint));
    for (lint, total) in totals {
        println!("{NAME}: {total:>6} {lint}");
    }
    Ok(tables.promotions(ledger))
}

/// Every finding in the named paths, each a violation.
fn named(
    root: &Path,
    prefix: &str,
    paths: &[String],
    findings: &[Finding],
) -> io::Result<Vec<String>> {
    let mut within = Vec::new();
    for path in paths {
        let located = repository_path(path, prefix)
            .ok_or_else(|| invalid(&format!("`{path}` is outside the repository")))?;
        let located = located
            .trim_start_matches("./")
            .trim_end_matches('/')
            .to_owned();
        fs::metadata(root.join(&located)).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("{NAME}: `{path}` names nothing in the repository: {error}"),
            )
        })?;
        within.push(located);
    }
    let violations: Vec<String> = findings
        .iter()
        .filter(|finding| {
            within
                .iter()
                .any(|path| inside(&finding.location.file, path))
        })
        .map(Finding::describe)
        .collect();
    println!(
        "{NAME}: {count} finding(s) of the final regime in {paths} named path(s)",
        count = violations.len(),
        paths = within.len()
    );
    Ok(violations)
}

/// Whether `file` is `path` or lies under it.
fn inside(file: &str, path: &str) -> bool {
    path.is_empty()
        || file == path
        || file
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// A path as the repository names it: relative to the root, with forward slashes.
///
/// A relative path is taken to be relative to the root already, and an absolute one outside the root is `None`.
fn repository_path(path: &str, prefix: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    if Path::new(&path).is_absolute() {
        path.strip_prefix(prefix).map(str::to_owned)
    } else {
        Some(path)
    }
}

/// Lint the workspace under the final regime and return what Cargo wrote to standard output.
fn lint(root: &Path, regime: &Regime) -> io::Result<String> {
    let mut arguments: Vec<String> = [
        "clippy",
        "--workspace",
        "--all-targets",
        "--all-features",
        "--message-format=json",
        "--target-dir",
        TARGET_DIRECTORY,
        "--",
    ]
    .map(str::to_owned)
    .into();
    arguments.extend(regime.clippy_arguments());
    let arguments: Vec<&OsStr> = arguments.iter().map(OsStr::new).collect();
    let configuration = root.join(FINAL_DIRECTORY);
    let finished = process::cargo(
        root,
        &arguments,
        &[("CLIPPY_CONF_DIR", configuration.as_os_str())],
    )?;
    let succeeded = finished.succeeded();
    let stderr = finished.stderr_text()?.to_owned();
    let output = String::from_utf8(finished.stdout).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Cargo's output is not UTF-8: {error}"),
        )
    })?;
    if succeeded {
        return Ok(output);
    }
    let errors = match diagnostics(&output, &root_prefix(root)) {
        Ok(read) => read
            .iter()
            .filter(|diagnostic| diagnostic.level == "error")
            .map(Diagnostic::describe)
            .collect::<Vec<String>>()
            .join("\n"),
        Err(reason) => reason.to_string(),
    };
    Err(io::Error::other(format!(
        "cargo clippy failed under the final regime:\n{errors}\n{stderr}"
    )))
}

/// The toolchain's lints and lint groups, read from `clippy-driver -W help`.
fn universe() -> io::Result<Universe> {
    let finished = process::program(
        Path::new("clippy-driver"),
        &[OsStr::new("-W"), OsStr::new("help")],
    )?;
    if !finished.succeeded() {
        return Err(io::Error::other(format!(
            "clippy-driver -W help failed: {}",
            finished.stderr_text()?.trim()
        )));
    }
    let text = String::from_utf8(finished.stdout).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("clippy-driver's lint list is not UTF-8: {error}"),
        )
    })?;
    Universe::read(&text).map_err(io::Error::other)
}

/// Every lint and group the toolchain knows, with the level each lint starts at.
#[derive(Debug, Default, PartialEq, Eq)]
struct Universe {
    /// Every lint, and its default level.
    defaults: BTreeMap<String, Level>,
    /// Every group, and the lints in it.
    groups: BTreeMap<String, BTreeSet<String>>,
}

/// The part of `-W help` a line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listing {
    /// Anything that is not a table of lints or of groups.
    Other,
    /// A table of lints: name, default level, meaning.
    Lints,
    /// A table of groups: name, then the lints in it.
    Groups,
}

impl Universe {
    /// Read the lint and group tables of `-W help`, with every name in the underscored form a table and a finding use.
    fn read(text: &str) -> Result<Self, StrictError> {
        let mut universe = Self::default();
        let mut listing = Listing::Other;
        for line in text.lines() {
            let row = line.trim();
            if row.starts_with("Lint checks ") {
                listing = Listing::Lints;
            } else if row.starts_with("Lint groups ") {
                listing = Listing::Groups;
            } else if row.ends_with(':') && !line.starts_with(' ') {
                listing = Listing::Other;
            } else if let Some((name, rest)) = row.split_once(char::is_whitespace) {
                universe.add(listing, name, rest.trim());
            }
        }
        if universe.defaults.is_empty() || universe.groups.is_empty() {
            return Err("the toolchain's lint list names no lint or no group".into());
        }
        Ok(universe)
    }

    /// Record one row of a table.
    fn add(&mut self, listing: Listing, name: &str, rest: &str) {
        if name == "name" || name.bytes().all(|byte| byte == b'-') {
            return;
        }
        match listing {
            Listing::Lints => {
                if let Some(level) = rest.split_whitespace().next().and_then(Level::named) {
                    self.defaults.insert(underscored(name), level);
                }
            },
            Listing::Groups if name != "warnings" => {
                let members = rest.split(',').map(|lint| underscored(lint.trim()));
                self.groups.insert(underscored(name), members.collect());
            },
            Listing::Groups | Listing::Other => {},
        }
    }

    /// Whether `name` is a lint or a group the toolchain knows.
    fn knows(&self, name: &str) -> bool {
        self.defaults.contains_key(name) || self.groups.contains_key(name)
    }

    /// Whether `group` is a group holding `lint`.
    fn holds(&self, group: &str, lint: &str) -> bool {
        self.groups
            .get(group)
            .is_some_and(|members| members.contains(lint))
    }

    /// The level `lint` starts at before any table sets it.
    fn default_level(&self, lint: &str) -> Level {
        self.defaults.get(lint).copied().unwrap_or(Level::Allow)
    }
}

/// A lint name as `-W help` spells it, with dashes, in the form a table and a finding use.
fn underscored(name: &str) -> String {
    name.replace('-', "_")
}

/// Every setting of the final table naming nothing the toolchain knows.
///
/// A misspelled lint would otherwise be a setting that is never owed anything and never found.
fn unknown(regime: &Regime, universe: &Universe) -> Vec<String> {
    regime
        .entries()
        .filter(|(_, name, _)| !name.starts_with("rustdoc::") && !universe.knows(name))
        .map(|(scope, name, _)| {
            format!(
                "{FINAL_TABLE} sets `{name}` in {scope}, and the toolchain knows no lint or group of that name",
                scope = scope.source()
            )
        })
        .collect()
}

/// Where a diagnostic points: a repository path and a place in it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Location {
    /// The file, relative to the root.
    file: String,
    /// The line, counted from one, or zero for a diagnostic about the whole crate.
    line: u64,
    /// The column, counted from one.
    column: u64,
    /// The first byte, which tells two findings at one place apart by where they start.
    start: u64,
    /// The byte after the last, which tells them apart by where they end.
    end: u64,
}

/// One diagnostic of the run, as much of it as this gate reads.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Diagnostic {
    /// The root file of the crate being compiled, relative to the workspace root.
    crate_root: String,
    /// The lint that raised it, when a lint did.
    lint: Option<String>,
    /// `warning`, `error`, `note` and the like.
    level: String,
    /// What it says.
    message: String,
    /// Where it points.
    location: Location,
}

impl Diagnostic {
    /// The diagnostic on one line.
    fn describe(&self) -> String {
        format!(
            "{place}: {message}",
            place = self.location.describe(),
            message = self.message
        )
    }
}

impl Location {
    /// `file:line:column`, or the file alone when the diagnostic is about the whole crate.
    fn describe(&self) -> String {
        if self.line == 0 {
            self.file.clone()
        } else {
            format!("{}:{}:{}", self.file, self.line, self.column)
        }
    }
}

/// Every compiler diagnostic in Cargo's JSON output about a file of the workspace.
fn diagnostics(output: &str, prefix: &str) -> Result<Vec<Diagnostic>, StrictError> {
    let mut read = Vec::new();
    for line in output
        .lines()
        .filter(|line| line.contains("\"reason\":\"compiler-message\""))
    {
        if let Some(diagnostic) = diagnostic(line, prefix)? {
            read.push(diagnostic);
        }
    }
    Ok(read)
}

/// One compiler message, or `None` when it is about a file outside the workspace.
fn diagnostic(line: &str, prefix: &str) -> Result<Option<Diagnostic>, StrictError> {
    let value = Json::parse(line)
        .map_err(|error| format!("a compiler message is not JSON this gate reads: {error:?}"))?;
    let Some(crate_root) = value
        .get("target")
        .and_then(|target| target.get("src_path"))
        .and_then(Json::as_text)
        .and_then(|path| repository_path(path, prefix))
    else {
        return Ok(None);
    };
    let message = value
        .get("message")
        .ok_or("a compiler message holds no diagnostic")?;
    let primary = message
        .get("spans")
        .and_then(Json::as_array)
        .and_then(|spans| {
            spans
                .iter()
                .find(|span| span.get("is_primary") == Some(&Json::Truth(true)))
        });
    let location = match primary {
        Some(span) => {
            let Some(file) = span
                .get("file_name")
                .and_then(Json::as_text)
                .and_then(|path| repository_path(path, prefix))
            else {
                return Ok(None);
            };
            Location {
                file,
                line: position(span, "line_start")?,
                column: position(span, "column_start")?,
                start: position(span, "byte_start")?,
                end: position(span, "byte_end")?,
            }
        },
        None => Location {
            file: crate_root.clone(),
            line: 0,
            column: 0,
            start: 0,
            end: 0,
        },
    };
    Ok(Some(Diagnostic {
        crate_root,
        lint: message
            .get("code")
            .and_then(|code| code.get("code"))
            .and_then(Json::as_text)
            .map(str::to_owned),
        level: text(message, "level"),
        message: text(message, "message"),
        location,
    }))
}

/// A string field of a JSON object, or nothing.
fn text(object: &Json, field: &str) -> String {
    object
        .get(field)
        .and_then(Json::as_text)
        .unwrap_or_default()
        .to_owned()
}

/// A position field of a span.
fn position(span: &Json, field: &str) -> Result<u64, StrictError> {
    let value = span
        .get(field)
        .and_then(Json::as_integer)
        .ok_or_else(|| format!("a span holds no `{field}`"))?;
    u64::try_from(value)
        .map_err(|error| StrictError(format!("a span's `{field}` is {value}: {error}")))
}

/// One thing the final regime objects to.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Finding {
    /// Where it is.
    location: Location,
    /// The lint that found it.
    lint: String,
    /// What the lint says.
    message: String,
}

impl Finding {
    /// The finding on one line.
    fn describe(&self) -> String {
        format!(
            "{place}: {lint}: {message}",
            place = self.location.describe(),
            lint = self.lint,
            message = self.message
        )
    }
}

/// What the final regime found, counted.
#[derive(Debug, Default)]
struct Measurement {
    /// Every finding, once each, in the order of their places.
    findings: Vec<Finding>,
    /// The findings counted by file and lint.
    ledger: Ledger,
    /// Every diagnostic that names no lint: the final configuration or table did not apply.
    refusals: Vec<String>,
}

impl Measurement {
    /// Keep the diagnostics the final regime counts, once each, and count them.
    ///
    /// A crate compiled twice, as a library and as its own unit tests, reports a finding in shared code twice, and it is one finding.
    fn new(diagnostics: Vec<Diagnostic>, regime: &Regime, universe: &Universe) -> Self {
        let mut findings = BTreeSet::new();
        let mut refusals = BTreeSet::new();
        for diagnostic in diagnostics {
            match diagnostic.lint {
                Some(lint) => {
                    if regime.counts(&lint, &diagnostic.crate_root, universe) {
                        findings.insert(Finding {
                            location: diagnostic.location,
                            lint,
                            message: diagnostic.message,
                        });
                    }
                },
                None => {
                    if diagnostic.level == "warning" || diagnostic.level == "error" {
                        refusals.insert(format!(
                            "the final regime did not apply cleanly: {}",
                            diagnostic.describe()
                        ));
                    }
                },
            }
        }
        let findings: Vec<Finding> = findings.into_iter().collect();
        let ledger = Ledger::tally(&findings, regime, universe);
        Self {
            findings,
            ledger,
            refusals: refusals.into_iter().collect(),
        }
    }
}

/// How loudly a lint is raised.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    /// Not at all.
    Allow,
    /// As a warning.
    Warn,
    /// As an error.
    Deny,
    /// As an error nothing inside may lower.
    Forbid,
}

impl Level {
    /// The level a table or an attribute names.
    fn named(name: &str) -> Option<Self> {
        match name {
            "allow" => Some(Self::Allow),
            "warn" => Some(Self::Warn),
            "deny" => Some(Self::Deny),
            "forbid" => Some(Self::Forbid),
            _ => None,
        }
    }

    /// The name a table and an attribute write.
    const fn name(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Warn => "warn",
            Self::Deny => "deny",
            Self::Forbid => "forbid",
        }
    }
}

/// One entry of a lint table: a level, and where a group stands among the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Setting {
    /// The level.
    level: Level,
    /// Cargo passes the settings in the order of this number, so a group set below zero comes before the lints set inside it.
    priority: i64,
    /// The names `unexpected_cfgs` expects, for the one setting that has them.
    check_cfg: Vec<String>,
}

impl Setting {
    /// A setting that is a level and nothing more.
    const fn plain(level: Level) -> Self {
        Self {
            level,
            priority: 0,
            check_cfg: Vec::new(),
        }
    }

    /// Read a setting's value: a level, or an inline table holding one.
    fn read(value: &str) -> Result<Self, StrictError> {
        if let Some(level) = string(value) {
            return Ok(Level::named(&level)
                .map(Self::plain)
                .ok_or_else(|| format!("`{level}` is not a lint level"))?);
        }
        let fields = value
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
            .ok_or_else(|| format!("`{value}` is neither a level nor an inline table"))?;
        let mut level = None;
        let mut setting = Self::plain(Level::Allow);
        for field in split_outside(fields, ',')
            .into_iter()
            .map(str::trim)
            .filter(|field| !field.is_empty())
        {
            let (name, field_value) =
                assignment(field).ok_or_else(|| format!("`{field}` is not `name = value`"))?;
            match name.as_str() {
                "level" => level = string(field_value).as_deref().and_then(Level::named),
                "priority" => {
                    setting.priority = field_value.parse().map_err(|error| {
                        format!("the priority `{field_value}` is not a number: {error}")
                    })?;
                },
                "check-cfg" => {
                    setting.check_cfg = strings(field_value)
                        .ok_or_else(|| format!("`{field_value}` is not a list of strings"))?;
                },
                other => {
                    return Err(format!("`{other}` is not a field of a lint setting").into());
                },
            }
        }
        setting.level = level.ok_or_else(|| format!("`{value}` names no lint level"))?;
        Ok(setting)
    }

    /// The setting as a table writes it.
    fn render(&self) -> String {
        if self.priority == 0 && self.check_cfg.is_empty() {
            return format!("\"{}\"", self.level.name());
        }
        let mut fields = vec![format!("level = \"{}\"", self.level.name())];
        if self.priority != 0 {
            fields.push(format!("priority = {}", self.priority));
        }
        if !self.check_cfg.is_empty() {
            fields.push(format!("check-cfg = [{}]", quoted(&self.check_cfg)));
        }
        format!("{{ {} }}", fields.join(", "))
    }
}

/// Where a setting applies.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    /// Every crate of the workspace.
    Workspace,
    /// The one crate whose root is this file.
    Root(String),
}

impl Scope {
    /// Whether `file` is compiled under this scope's settings.
    ///
    /// A crate root's settings reach every file of the directory it is in, which is where the modules of a crate are.
    fn holds(&self, file: &str) -> bool {
        match self {
            Self::Workspace => true,
            Self::Root(root) => root
                .rsplit_once('/')
                .is_some_and(|(directory, _)| inside(file, directory)),
        }
    }

    /// Where the settings of this scope are in force.
    fn source(&self) -> String {
        match self {
            Self::Workspace => format!("the [workspace.lints] of {REAL_TABLE}"),
            Self::Root(root) => format!("the crate root {root}"),
        }
    }

    /// How to put `setting` of `name` in force.
    fn instruction(&self, name: &str, setting: &Setting) -> String {
        match self {
            Self::Workspace => {
                let (tool, bare) = name.split_once("::").unwrap_or(("rust", name));
                format!(
                    "write `{bare} = {setting}` in the [workspace.lints.{tool}] of {REAL_TABLE}",
                    setting = setting.render()
                )
            },
            Self::Root(root) => format!(
                "name `{name}` in a `#![{level}(...)]` of {root}",
                level = setting.level.name()
            ),
        }
    }
}

/// What a table file holds besides lint tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// Nothing: every table is a lint table, of the workspace or of a crate root.
    Final,
    /// A manifest, whose other tables are none of this gate's business.
    Manifest,
}

/// A lint regime: every setting, by scope and then by the lint's name.
///
/// A name is qualified by its tool as a finding names it: `clippy::panic`, `rustdoc::bare_urls`, and rustc's own lints bare.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Regime {
    /// The settings.
    settings: BTreeMap<Scope, BTreeMap<String, Setting>>,
}

impl Regime {
    /// Read the lint tables of `text`.
    fn read(text: &str, form: Form) -> Result<Self, StrictError> {
        let mut regime = Self::default();
        let mut table: Option<(Scope, String)> = None;
        for (index, line) in logical_lines(text) {
            let line = line.as_str();
            if line.is_empty() {
                continue;
            }
            if let Some(header) = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
            {
                table = section(header, form).map_err(|reason| StrictError::at(index, reason))?;
                continue;
            }
            let Some((scope, tool)) = &table else {
                if form == Form::Final {
                    return Err(StrictError::at(
                        index,
                        format!("`{line}` is outside a lint table"),
                    ));
                }
                continue;
            };
            let (name, value) = assignment(line).ok_or_else(|| {
                StrictError::at(index, format!("`{line}` is not `lint = setting`"))
            })?;
            let setting = Setting::read(value).map_err(|reason| StrictError::at(index, reason))?;
            let name = qualified(tool, &name).map_err(|reason| StrictError::at(index, reason))?;
            let settings = regime.settings.entry(scope.clone()).or_default();
            if settings.insert(name.clone(), setting).is_some() {
                return Err(StrictError::at(index, format!("`{name}` is set twice")));
            }
        }
        Ok(regime)
    }

    /// The setting of `name` in `scope`.
    fn get(&self, scope: &Scope, name: &str) -> Option<&Setting> {
        self.settings.get(scope)?.get(name)
    }

    /// Every setting, with its scope and name.
    fn entries(&self) -> impl Iterator<Item = (&Scope, &String, &Setting)> {
        self.settings.iter().flat_map(|(scope, settings)| {
            settings
                .iter()
                .map(move |(name, setting)| (scope, name, setting))
        })
    }

    /// Every crate root this regime sets lints for.
    fn roots(&self) -> impl Iterator<Item = &String> {
        self.settings.keys().filter_map(|scope| match scope {
            Scope::Root(root) => Some(root),
            Scope::Workspace => None,
        })
    }

    /// The arguments Clippy is given after `--`: every setting, then the cap, then the expected names.
    ///
    /// The workspace's settings come in the order Cargo passes a `[lints]` table's, by priority and then by name, so a group comes before the lints set inside it.
    /// A crate root's settings come after them at no more than `deny`, since they reach every crate and a `forbid` would refuse an `expect` a crate is allowed to write.
    /// Rustdoc's lints are left out, because Clippy does not run them.
    fn clippy_arguments(&self) -> Vec<String> {
        let mut workspace: Vec<(&String, &Setting)> = self
            .settings
            .get(&Scope::Workspace)
            .into_iter()
            .flatten()
            .filter(|(name, _)| !name.starts_with("rustdoc::"))
            .collect();
        workspace.sort_by_key(|&(name, setting)| (setting.priority, name));
        let mut rooted: BTreeMap<&String, Level> = BTreeMap::new();
        for (scope, name, setting) in self.entries() {
            if matches!(scope, Scope::Root(_)) {
                let level = rooted.entry(name).or_insert(Level::Allow);
                *level = (*level).max(setting.level.min(Level::Deny));
            }
        }
        let mut arguments: Vec<String> = workspace
            .into_iter()
            .map(|(name, setting)| format!("--{}={name}", setting.level.name()))
            .collect();
        arguments.extend(
            rooted
                .into_iter()
                .map(|(name, level)| format!("--{}={name}", level.name())),
        );
        arguments.push("--cap-lints=warn".to_owned());
        let expected: BTreeSet<&String> = self
            .entries()
            .flat_map(|(_, _, setting)| &setting.check_cfg)
            .collect();
        arguments.extend(
            expected
                .into_iter()
                .map(|name| format!("--check-cfg={name}")),
        );
        arguments
    }

    /// The level the workspace's settings give `lint`: its own setting, else that of the last group holding it in Cargo's order, else the toolchain's default.
    fn workspace_level(&self, lint: &str, universe: &Universe) -> Level {
        let Some(workspace) = self.settings.get(&Scope::Workspace) else {
            return universe.default_level(lint);
        };
        if let Some(setting) = workspace.get(lint) {
            return setting.level;
        }
        workspace
            .iter()
            .filter(|(name, _)| universe.holds(name, lint))
            .max_by_key(|&(name, setting)| (setting.priority, name))
            .map_or_else(
                || universe.default_level(lint),
                |(_, setting)| setting.level,
            )
    }

    /// Whether a finding of `lint`, in the crate whose root is `crate_root`, is this regime's.
    ///
    /// A lint only crate roots set reaches every crate through the command line, and is this regime's only in a crate whose root sets it.
    fn counts(&self, lint: &str, crate_root: &str, universe: &Universe) -> bool {
        let rooted = self
            .entries()
            .any(|(scope, name, _)| matches!(scope, Scope::Root(_)) && name == lint);
        !rooted
            || self
                .get(&Scope::Root(crate_root.to_owned()), lint)
                .is_some()
            || self.workspace_level(lint, universe) != Level::Allow
    }
}

/// Which lint table a header opens, or `None` for a table the form skips.
fn section(header: &str, form: Form) -> Result<Option<(Scope, String)>, StrictError> {
    let segments = key_segments(header).unwrap_or_default();
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    match (segments.as_slice(), form) {
        (["workspace", "lints", tool], _) => Ok(Some((Scope::Workspace, (*tool).to_owned()))),
        (["roots", root, tool], Form::Final) => {
            Ok(Some((Scope::Root((*root).to_owned()), (*tool).to_owned())))
        },
        (_, Form::Manifest) => Ok(None),
        (_, Form::Final) => Err(format!("`[{header}]` is not a lint table").into()),
    }
}

/// A lint's name as a finding names it, from the tool whose table sets it.
fn qualified(tool: &str, name: &str) -> Result<String, StrictError> {
    match tool {
        "rust" => Ok(name.to_owned()),
        "clippy" | "rustdoc" => Ok(format!("{tool}::{name}")),
        other => Err(format!("`{other}` is not a lint tool").into()),
    }
}

/// The lint settings a crate root's inner attributes make: `#![deny(clippy::a, clippy::b)]` sets two, at `deny`.
///
/// Read from the tokens rustc reads, so an attribute in a comment is none; a doc comment is lexed as an attribute whose tokens all lie inside it, and it is set aside whole.
fn root_attributes(source: &str) -> Result<BTreeMap<String, Setting>, StrictError> {
    let ranges = syntax::token_ranges(source).map_err(|error| error.to_string())?;
    let comments: Vec<&Range<usize>> = ranges
        .iter()
        .filter(|range| {
            source
                .get((*range).clone())
                .is_some_and(|token| token.starts_with("//") || token.starts_with("/*"))
        })
        .collect();
    let tokens: Vec<&str> = ranges
        .iter()
        .filter(|range| {
            !comments
                .iter()
                .any(|comment| comment.start <= range.start && range.end <= comment.end)
        })
        .filter_map(|range| source.get(range.clone()))
        .collect();
    let mut settings = BTreeMap::new();
    let mut stack = Vec::new();
    let mut rest = tokens.as_slice();
    while let Some((first, tail)) = rest.split_first() {
        if stack.is_empty()
            && let ["#", "!", "[", level, "(", inner @ ..] = rest
            && let Some(level) = Level::named(level)
        {
            let (lints, after) = attribute_list(inner)
                .ok_or_else(|| format!("a `#![{}(` attribute is not closed", level.name()))?;
            for lint in lints {
                if settings
                    .insert(lint.clone(), Setting::plain(level))
                    .is_some()
                {
                    return Err(format!("`{lint}` is set twice").into());
                }
            }
            rest = after;
            continue;
        }
        nested(&mut stack, first);
        rest = tail;
    }
    Ok(settings)
}

/// Track open delimiters while reading a token list.
fn nested(stack: &mut Vec<()>, token: &str) {
    match token {
        "(" | "[" | "{" => stack.push(()),
        ")" | "]" | "}" => {
            stack.pop();
        },
        _ => {},
    }
}

/// The lints of an attribute's list, whose tokens follow its opening parenthesis, and the tokens after its closing bracket.
///
/// A `reason = "…"` item names no lint and is passed over.
fn attribute_list<'tokens, 'source>(
    tokens: &'tokens [&'source str],
) -> Option<(Vec<String>, &'tokens [&'source str])> {
    let mut items: Vec<Vec<&str>> = vec![Vec::new()];
    let mut stack = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if stack.is_empty() && *token == ")" {
            let after = tokens
                .get(index.checked_add(1)?..)?
                .strip_prefix(&["]"][..])?;
            let lints = items
                .into_iter()
                .filter(|item| !item.is_empty() && !item.contains(&"="))
                .map(|item| item.concat())
                .collect();
            return Some((lints, after));
        }
        if stack.is_empty() && *token == "," {
            items.push(Vec::new());
            continue;
        }
        nested(&mut stack, token);
        items.last_mut()?.push(*token);
    }
    None
}

/// A setting of a Clippy configuration, with every space outside a string taken out.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    /// A number, a boolean or a string.
    Scalar(String),
    /// A list, whose order means nothing.
    List(BTreeSet<String>),
}

impl Value {
    /// Read a value.
    fn read(text: &str) -> Self {
        let text = text.trim();
        match text
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            Some(inner) => Self::List(
                split_outside(inner, ',')
                    .into_iter()
                    .map(compact)
                    .filter(|item| !item.is_empty())
                    .collect(),
            ),
            None => Self::Scalar(compact(text)),
        }
    }
}

/// A Clippy configuration: every setting, by name.
type Configuration = BTreeMap<String, Value>;

/// Read a Clippy configuration, whose lists may run over several lines.
fn configuration(text: &str) -> Result<Configuration, StrictError> {
    let mut read = Configuration::new();
    let mut pending: Option<(String, String)> = None;
    for (index, line) in (1_usize..).zip(text.lines()) {
        let line = content(line);
        let (name, value) = match pending.take() {
            Some((name, value)) => (name, format!("{value} {line}")),
            None if line.is_empty() => continue,
            None => {
                let (name, value) = assignment(line)
                    .ok_or_else(|| format!("line {index}: `{line}` is not `name = value`"))?;
                (name, value.to_owned())
            },
        };
        if unclosed(&value) {
            pending = Some((name, value));
        } else if read.insert(name.clone(), Value::read(&value)).is_some() {
            return Err(format!("`{name}` is set twice").into());
        }
    }
    match pending {
        Some((name, _)) => Err(format!("`{name}` opens a list it never closes").into()),
        None => Ok(read),
    }
}

/// The debt of the lints [`GOVERNED`] names for a Clippy setting, or `None` when it names none.
fn governed_debt(key: &str, ledger: &Ledger) -> Option<usize> {
    GOVERNED
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, lints)| ledger.debt_for(&Scope::Workspace, lints))
}

/// A line before its comment, trimmed.
fn content(line: &str) -> &str {
    shared::before_comment(line).trim()
}

/// Every line of `text` without its comment, with each array taplo spreads over several lines joined back onto the line it opens on, and with the zero-based index of that line.
///
/// Taplo writes an array too wide for its column one element to a line, inside an inline table too, where TOML allows the newlines; a line that ends after such an array's `[` or after one of its commas continues on the next.
fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut continued = false;
    for (index, line) in (1_usize..).zip(text.lines()) {
        let line = content(line);
        if let Some((_, joined)) = found.last_mut().filter(|_| continued) {
            joined.push(' ');
            joined.push_str(line);
        } else {
            found.push((index, line.to_owned()));
        }
        continued = line.ends_with('[') || line.ends_with(',');
    }
    found
}

/// `text` split at every `separator` outside a string, a list and an inline table.
///
/// Strings are basic strings without escapes, the one kind these files write.
fn split_outside(text: &str, separator: char) -> Vec<&str> {
    let mut stack = Vec::new();
    let mut quoted = false;
    text.split(|character| {
        match character {
            '"' => quoted = !quoted,
            '[' | '{' if !quoted => stack.push(()),
            ']' | '}' if !quoted => {
                stack.pop();
            },
            _ => return character == separator && !quoted && stack.is_empty(),
        }
        false
    })
    .collect()
}

/// Whether `text` opens a list or an inline table it does not close.
fn unclosed(text: &str) -> bool {
    let mut stack = Vec::new();
    let mut quoted = false;
    for character in text.chars() {
        match character {
            '"' => quoted = !quoted,
            '[' | '{' if !quoted => stack.push(()),
            ']' | '}' if !quoted => {
                stack.pop();
            },
            _ => {},
        }
    }
    !stack.is_empty()
}

/// `text` with every space outside a string taken out.
fn compact(text: &str) -> String {
    let mut quoted = false;
    text.chars()
        .filter(|character| {
            if *character == '"' {
                quoted = !quoted;
            }
            quoted || !character.is_whitespace()
        })
        .collect()
}

/// A `name = value` line, split at its one `=` outside a string, a list and an inline table.
fn assignment(line: &str) -> Option<(String, &str)> {
    let parts = split_outside(line, '=');
    let [name, value] = parts.as_slice() else {
        return None;
    };
    Some((key(name.trim())?, value.trim()))
}

/// The segments of a dotted key: `roots."crates/jlreq/src/lib.rs".clippy` has three.
fn key_segments(text: &str) -> Option<Vec<String>> {
    split_outside(text, '.')
        .into_iter()
        .map(|segment| key(segment.trim()))
        .collect()
}

/// One key: a bare key, or a basic string.
fn key(text: &str) -> Option<String> {
    if text.starts_with('"') {
        return string(text);
    }
    let bare = !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    bare.then(|| text.to_owned())
}

/// The contents of a basic string without escapes.
fn string(text: &str) -> Option<String> {
    let inner = text.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains(['"', '\\'])).then(|| inner.to_owned())
}

/// The strings of a list of them.
fn strings(text: &str) -> Option<Vec<String>> {
    let inner = text.trim().strip_prefix('[')?.strip_suffix(']')?;
    split_outside(inner, ',')
        .into_iter()
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(string)
        .collect()
}

/// Names written as a list of basic strings.
fn quoted<'name>(names: impl IntoIterator<Item = &'name String>) -> String {
    names
        .into_iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<String>>()
        .join(", ")
}

/// The debt: every finding counted by file and lint, and the final table's groups each counted lint is in.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Ledger {
    /// For each counted lint in a group the final table sets, those groups.
    groups: BTreeMap<String, BTreeSet<String>>,
    /// For each file, the count of each lint's findings in it.
    files: BTreeMap<String, BTreeMap<String, usize>>,
}

/// The table of the ledger a line belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum LedgerTable {
    /// Before the first table.
    Preamble,
    /// The groups of each lint.
    Groups,
    /// The counts of one file.
    File(String),
}

impl Ledger {
    /// Count `findings`, and record the groups of the workspace table holding each lint found.
    fn tally(findings: &[Finding], regime: &Regime, universe: &Universe) -> Self {
        let mut ledger = Self::default();
        let keys = findings
            .iter()
            .map(|finding| (finding.location.file.as_str(), finding.lint.as_str()));
        for ((file, lint), count) in shared::frequencies(keys) {
            ledger
                .files
                .entry(file.to_owned())
                .or_default()
                .insert(lint.to_owned(), count);
        }
        let groups: Vec<&String> = regime
            .settings
            .get(&Scope::Workspace)
            .into_iter()
            .flat_map(BTreeMap::keys)
            .filter(|name| universe.groups.contains_key(*name))
            .collect();
        let lints: Vec<String> = ledger.totals().into_keys().map(str::to_owned).collect();
        for lint in lints {
            let holding: BTreeSet<String> = groups
                .iter()
                .filter(|group| universe.holds(group, &lint))
                .map(|group| (*group).clone())
                .collect();
            if !holding.is_empty() {
                ledger.groups.insert(lint, holding);
            }
        }
        ledger
    }

    /// Every count, added up.
    fn total(&self) -> usize {
        self.files.values().flat_map(BTreeMap::values).sum()
    }

    /// Each lint's count over every file.
    fn totals(&self) -> BTreeMap<&str, usize> {
        let mut counts: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (lint, count) in self.files.values().flatten() {
            counts.entry(lint).or_default().push(*count);
        }
        counts
            .into_iter()
            .map(|(name, column)| (name, column.into_iter().sum()))
            .collect()
    }

    /// The count of `lint` in `file`.
    fn count(&self, file: &str, lint: &str) -> usize {
        self.files
            .get(file)
            .and_then(|lints| lints.get(lint))
            .copied()
            .unwrap_or(0)
    }

    /// How many counts are below the ones `recorded` holds.
    fn fallen(&self, recorded: &Self) -> usize {
        recorded
            .files
            .iter()
            .flat_map(|(file, lints)| lints.iter().map(move |(lint, count)| (file, lint, count)))
            .filter(|&(file, lint, count)| self.count(file, lint) < *count)
            .count()
    }

    /// What `name` is owed in `scope`: the count of every finding in the scope's files whose lint is `name` or is in the group `name`.
    fn debt(&self, scope: &Scope, name: &str) -> usize {
        self.debt_for(scope, &[name])
    }

    /// Count each finding once when a setting governs several names.
    fn debt_for(&self, scope: &Scope, names: &[&str]) -> usize {
        self.files
            .iter()
            .filter(|(file, _)| scope.holds(file))
            .flat_map(|(_, lints)| lints)
            .filter(|(lint, _)| {
                names.iter().any(|&name| {
                    *lint == name
                        || self
                            .groups
                            .get(*lint)
                            .is_some_and(|groups| groups.contains(name))
                })
            })
            .map(|(_, count)| count)
            .sum()
    }

    /// The ledger as the gate writes it.
    fn render(&self) -> String {
        let mut lines = vec![LEDGER_PREAMBLE.to_owned(), "[groups]".to_owned()];
        lines.extend(
            self.groups
                .iter()
                .map(|(lint, groups)| format!("\"{lint}\" = [{}]", quoted(groups))),
        );
        for (file, lints) in &self.files {
            lines.push(String::new());
            lines.push(format!("[files.\"{file}\"]"));
            lines.extend(
                lints
                    .iter()
                    .map(|(lint, count)| format!("\"{lint}\" = {count}")),
            );
        }
        lines.push(String::new());
        lines.join("\n")
    }

    /// Read a ledger this gate wrote.
    fn read(text: &str) -> Result<Self, StrictError> {
        let mut ledger = Self::default();
        let mut table = LedgerTable::Preamble;
        for (index, line) in (1_usize..).zip(text.lines()) {
            let line = content(line);
            if line.is_empty() {
                continue;
            }
            if let Some(header) = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
            {
                table = ledger_table(header).ok_or_else(|| {
                    StrictError::at(index, format!("`[{header}]` is not a table of the ledger"))
                })?;
                continue;
            }
            let (name, value) = assignment(line)
                .ok_or_else(|| StrictError::at(index, format!("`{line}` is not `name = value`")))?;
            let repeated = match &table {
                LedgerTable::Preamble => {
                    return Err(StrictError::at(
                        index,
                        format!("`{name}` is outside a table"),
                    ));
                },
                LedgerTable::Groups => {
                    let groups = strings(value).ok_or_else(|| {
                        StrictError::at(index, format!("`{value}` is not a list of groups"))
                    })?;
                    ledger
                        .groups
                        .insert(name.clone(), groups.into_iter().collect())
                        .is_some()
                },
                LedgerTable::File(file) => {
                    let count = value.parse().map_err(|error| {
                        StrictError::at(index, format!("`{value}` is not a count: {error}"))
                    })?;
                    ledger
                        .files
                        .entry(file.clone())
                        .or_default()
                        .insert(name.clone(), count)
                        .is_some()
                },
            };
            if repeated {
                return Err(StrictError::at(index, format!("`{name}` is written twice")));
            }
        }
        if shared::checked_total(ledger.files.values().flat_map(BTreeMap::values).copied())
            .is_none()
        {
            return Err("the finding count exceeds the host range".into());
        }
        Ok(ledger)
    }
}

/// Which table of the ledger a header opens.
fn ledger_table(header: &str) -> Option<LedgerTable> {
    let segments = key_segments(header)?;
    match segments.as_slice() {
        [groups] if groups == "groups" => Some(LedgerTable::Groups),
        [files, file] if files == "files" => Some(LedgerTable::File(file.clone())),
        _ => None,
    }
}

/// Read the ceiling: one count, after its comments.
fn ceiling(text: &str) -> Result<usize, StrictError> {
    let mut counts = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let (Some(count), None) = (counts.next(), counts.next()) else {
        return Err("the ceiling holds one count and nothing else".into());
    };
    count
        .parse()
        .map_err(|error| StrictError(format!("`{count}` is not a count: {error}")))
}

/// Every count the measurement holds above the ledger, with the place of every finding that count is made of.
fn ratchet(measured: &Measurement, recorded: &Ledger) -> Vec<String> {
    let mut violations = Vec::new();
    for (file, lints) in &measured.ledger.files {
        for (lint, count) in lints {
            let budget = recorded.count(file, lint);
            if *count <= budget {
                continue;
            }
            let places: Vec<String> = measured
                .findings
                .iter()
                .filter(|finding| finding.location.file == *file && finding.lint == *lint)
                .map(|finding| format!("\n  {}", finding.describe()))
                .collect();
            violations.push(format!(
                "{file}: {count} finding(s) of `{lint}` where the ledger holds {budget}; fix the new one, since `--bless` never records a rise:{}",
                places.concat()
            ));
        }
    }
    violations
}

/// Every counted lint whose groups the toolchain now gives differently from the ledger.
fn drift(measured: &Ledger, recorded: &Ledger) -> Vec<String> {
    let before = recorded.totals();
    measured
        .totals()
        .into_keys()
        .filter(|lint| before.contains_key(lint))
        .filter(|lint| measured.groups.get(*lint) != recorded.groups.get(*lint))
        .map(|lint| {
            format!("the toolchain puts `{lint}` in other groups of the final table than {LEDGER} records; `--bless` records them")
        })
        .collect()
}

/// Why `measured` may not replace `recorded`: a lint whose total rose, or a total above the ceiling.
fn refusals(measured: &Ledger, recorded: &Ledger, ceiling: Option<usize>) -> Vec<String> {
    let before = recorded.totals();
    let mut refused: Vec<String> = measured
        .totals()
        .into_iter()
        .filter_map(|(lint, total)| {
            let held = before.get(lint).copied().unwrap_or(0);
            (total > held).then(|| {
                format!("`{lint}` finds {total} across the workspace where {LEDGER} holds {held}; `--bless` only records a fall")
            })
        })
        .collect();
    if let Some(ceiling) = ceiling.filter(|ceiling| measured.total() > *ceiling) {
        refused.push(format!(
            "the final regime finds {total}, above the {ceiling} of {CEILING}; `--bless` only records a fall",
            total = measured.total()
        ));
    }
    refused
}

/// Everything the gate reads besides the run: the two regimes, the two Clippy configurations, the ledger and the ceiling.
#[derive(Debug)]
struct Tables {
    /// The final lint table.
    final_regime: Regime,
    /// The lint settings in force: `Cargo.toml`'s table and the attributes of every crate root the final table names.
    real_regime: Regime,
    /// The final Clippy configuration.
    final_configuration: Configuration,
    /// The Clippy configuration in force.
    real_configuration: Configuration,
    /// The ledger, unless none has been written.
    ledger: Option<Ledger>,
    /// The ceiling, unless none has been written.
    ceiling: Option<usize>,
}

impl Tables {
    /// Read every table under `root`.
    fn read(root: &Path) -> io::Result<Self> {
        let final_regime = Regime::read(&required(root, FINAL_TABLE)?, Form::Final)
            .map_err(|reason| unreadable(FINAL_TABLE, &reason))?;
        let mut real_regime = Regime::read(&required(root, REAL_TABLE)?, Form::Manifest)
            .map_err(|reason| unreadable(REAL_TABLE, &reason))?;
        for crate_root in final_regime.roots() {
            let settings = root_attributes(&required(root, crate_root)?)
                .map_err(|reason| unreadable(crate_root, &reason))?;
            if !settings.is_empty() {
                real_regime
                    .settings
                    .insert(Scope::Root(crate_root.clone()), settings);
            }
        }
        Ok(Self {
            final_regime,
            real_regime,
            final_configuration: configuration(&required(root, FINAL_CONFIGURATION)?)
                .map_err(|reason| unreadable(FINAL_CONFIGURATION, &reason))?,
            real_configuration: configuration(&required(root, REAL_CONFIGURATION)?)
                .map_err(|reason| unreadable(REAL_CONFIGURATION, &reason))?,
            ledger: optional(root, LEDGER)?
                .map(|text| Ledger::read(&text))
                .transpose()
                .map_err(|reason| unreadable(LEDGER, &reason))?,
            ceiling: optional(root, CEILING)?
                .map(|text| ceiling(&text))
                .transpose()
                .map_err(|reason| unreadable(CEILING, &reason))?,
        })
    }

    /// Every setting that should have moved and every setting that should not be where it is, given the debt in `ledger`.
    fn promotions(&self, ledger: &Ledger) -> Vec<String> {
        let mut violations = regime_promotions(&self.final_regime, &self.real_regime, ledger);
        violations.extend(configuration_promotions(
            &self.final_configuration,
            &self.real_configuration,
            ledger,
        ));
        violations
    }
}

/// The text of a file the gate cannot run without.
fn required(root: &Path, path: &str) -> io::Result<String> {
    fs::read_to_string(root.join(path))
        .map_err(|error| io::Error::new(error.kind(), format!("{path}: {error}")))
}

/// The text of a file that is absent until the gate first writes it.
fn optional(root: &Path, path: &str) -> io::Result<Option<String>> {
    match fs::read_to_string(root.join(path)) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io::Error::new(error.kind(), format!("{path}: {error}"))),
    }
}

/// Both directions of the rule for lint settings.
///
/// A final setting the real regime does not hold is still owed debt, and a real setting is the final one or its lint is still owed debt.
fn regime_promotions(final_regime: &Regime, real: &Regime, ledger: &Ledger) -> Vec<String> {
    let mut violations = Vec::new();
    for (scope, name, setting) in final_regime.entries() {
        if real.get(scope, name) != Some(setting) && ledger.debt(scope, name) == 0 {
            violations.push(format!(
                "`{name}` has no debt left in {LEDGER}: {}",
                scope.instruction(name, setting)
            ));
        }
    }
    for (scope, name, setting) in real.entries() {
        if final_regime.get(scope, name) != Some(setting) && ledger.debt(scope, name) == 0 {
            let remedy = final_regime.get(scope, name).map_or_else(
                || format!("remove it, or set it in {FINAL_TABLE}"),
                |wanted| scope.instruction(name, wanted),
            );
            violations.push(format!(
                "{source} sets `{name}` to {held}, which is not the final setting, and nothing it governs has debt left in {LEDGER}: {remedy}",
                source = scope.source(),
                held = setting.render()
            ));
        }
    }
    violations
}

/// Both directions of the rule for Clippy's configuration.
///
/// A final setting the real configuration does not hold is still owed debt, and every real setting is in the final configuration, which keeps every entry of a real list.
fn configuration_promotions(
    final_configuration: &Configuration,
    real: &Configuration,
    ledger: &Ledger,
) -> Vec<String> {
    let mut violations = Vec::new();
    for (key, wanted) in final_configuration {
        let held = real.get(key);
        if held == Some(wanted) {
            continue;
        }
        if let (Some(Value::List(held)), Value::List(wanted)) = (held, wanted) {
            let dropped: Vec<&str> = held.difference(wanted).map(String::as_str).collect();
            if !dropped.is_empty() {
                violations.push(format!(
                    "{REAL_CONFIGURATION}'s `{key}` holds `{}`, which {FINAL_CONFIGURATION}'s does not; the final configuration keeps every entry the real one has",
                    dropped.join("`, `")
                ));
                continue;
            }
        }
        match governed_debt(key, ledger) {
            None => violations.push(format!(
                "`{key}` differs between {FINAL_CONFIGURATION} and {REAL_CONFIGURATION}, and GOVERNED in xtask/src/strict.rs names no lint for it, so its debt cannot be read"
            )),
            Some(0) => violations.push(format!(
                "`{key}` governs nothing with debt left in {LEDGER}: set it in {REAL_CONFIGURATION} as {FINAL_CONFIGURATION} does"
            )),
            Some(_) => {},
        }
    }
    for key in real
        .keys()
        .filter(|key| !final_configuration.contains_key(*key))
    {
        violations.push(format!(
            "{REAL_CONFIGURATION} sets `{key}`, which {FINAL_CONFIGURATION} does not; the final configuration carries every setting the real one has"
        ));
    }
    violations
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use std::io;

    use super::{
        CEILING, Configuration, Diagnostic, Finding, Form, LEDGER, Ledger, Level, Location,
        Measurement, Regime, Request, Scope, Setting, Tables, Universe, Value, assignment, bless,
        ceiling, check, compact, configuration, configuration_promotions, diagnostics, drift,
        governed_debt, inside, key_segments, named, ratchet, refusals, regime_promotions,
        repository_path, request, root_attributes, root_prefix, run, section, split_outside,
        string, strings, unclosed, unknown,
    };
    use crate::shared::workspace_root;
    use crate::write::Scratch;

    /// The workspace root the fixtures' Cargo writes before a path under it.
    const PREFIX: &str = "/w/";

    /// A fragment of `-W help`: two tables of lints and two of groups, around the rows a reader skips.
    const HELP: &str = "
Available lint options:
    -W <foo>           Warn about <foo>

Lint checks provided by rustc:

                 name  default  meaning
                 ----  -------  -------
            dead-code  warn     detects unused items
         missing-docs  allow    detects missing documentation

Lint groups provided by rustc:

                 name  sub-lints
                 ----  ---------
             warnings  all lints that are set to issue warnings
               unused  dead-code, unused-variables

Lint checks loaded by this crate:

                 name  default  meaning
                 ----  -------  -------
    clippy::too-many-lines  allow  a function is too long
             clippy::panic  allow  a panic
         clippy::float-cmp  allow  a float comparison
    clippy::missing-docs-in-private-items  allow  a private item without documentation
    clippy::too-many-arguments  warn  too many arguments

Lint groups loaded by this crate:

                 name  sub-lints
                 ----  ---------
      clippy::pedantic  clippy::too-many-lines, clippy::float-cmp
";

    /// A final table with a group, a rustdoc lint, an allowed lint, expected names and two crate roots.
    const FINAL: &str = r#"# A comment before the first table.

[workspace.lints.rust]
unused = { level = "deny", priority = -1 }
missing_docs = "deny"
unexpected_cfgs = { level = "deny", check-cfg = ["cfg(docsrs)", "cfg(kani)"] }

[workspace.lints.rustdoc]
bare_urls = "deny"

[workspace.lints.clippy]
pedantic = { level = "deny", priority = -1 }
panic = "deny"
module_name_repetitions = "allow"

[roots."crates/core/src/lib.rs".clippy]
float_cmp = "forbid"
missing_docs_in_private_items = "forbid"

[roots."crates/facade/src/lib.rs".clippy]
missing_docs_in_private_items = "deny"
"#;

    fn universe() -> Universe {
        Universe::read(HELP).expect("the fixture lists lints and groups")
    }

    fn final_regime() -> Regime {
        Regime::read(FINAL, Form::Final).expect("the fixture is a final table")
    }

    /// A compiler message about the crate whose root is `crate_root`, pointing at `line` of `file` when there is a file.
    fn message(crate_root: &str, code: Option<&str>, place: Option<(&str, u64)>) -> String {
        let code = code.map_or_else(
            || "null".to_owned(),
            |code| format!(r#"{{"code":"{code}","explanation":null}}"#),
        );
        let spans = place.map_or_else(String::new, |(file, line)| {
            format!(
                r#"{{"byte_start":{line}0,"byte_end":{line}5,"column_start":3,"column_end":8,"file_name":"{file}","is_primary":true,"line_start":{line},"line_end":{line},"label":null,"text":[]}}"#
            )
        });
        format!(
            r#"{{"reason":"compiler-message","package_id":"p","manifest_path":"/w/Cargo.toml","target":{{"kind":["lib"],"name":"a","src_path":"/w/{crate_root}"}},"message":{{"rendered":"r","children":[],"code":{code},"level":"warning","message":"it says so","spans":[{spans}]}}}}"#
        )
    }

    /// A finding of `lint` on line `number` of `file`.
    fn finding(file: &str, number: u64, lint: &str) -> Finding {
        Finding {
            location: Location {
                file: file.to_owned(),
                line: number,
                column: 1,
                start: number,
                end: number
                    .checked_add(1)
                    .expect("the fixture ends within the file"),
            },
            lint: lint.to_owned(),
            message: "it says so".to_owned(),
        }
    }

    /// A ledger of `counts`, each a file, a lint and a count, with `groups` recorded for its lints.
    fn ledger(counts: &[(&str, &str, usize)], groups: &[(&str, &str)]) -> Ledger {
        let mut built = Ledger::default();
        for (file, lint, count) in counts {
            built
                .files
                .entry((*file).to_owned())
                .or_default()
                .insert((*lint).to_owned(), *count);
        }
        for (lint, group) in groups {
            built
                .groups
                .entry((*lint).to_owned())
                .or_default()
                .insert((*group).to_owned());
        }
        built
    }

    /// Tables in which the real regime and configuration are already the final ones.
    fn settled(recorded: Option<Ledger>, held: Option<usize>) -> Tables {
        Tables {
            final_regime: final_regime(),
            real_regime: final_regime(),
            final_configuration: Configuration::new(),
            real_configuration: Configuration::new(),
            ledger: recorded,
            ceiling: held,
        }
    }

    fn arguments(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_request_is_a_check_a_blessing_or_a_list_of_paths() {
        assert_eq!(request(&[]).expect("no argument"), Request::Check);
        assert_eq!(
            request(&arguments(&["--bless"])).expect("bless"),
            Request::Bless
        );
        assert_eq!(
            request(&arguments(&["--files", "a.rs", "b"])).expect("files"),
            Request::Files(arguments(&["a.rs", "b"]))
        );
        for refused in [
            &["--files"][..],
            &["--bless", "--files", "a.rs"],
            &["--files", "a.rs", "--files"],
            &["a.rs"],
            &["--quiet"],
        ] {
            let error = request(&arguments(refused)).expect_err("refused");
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{refused:?}");
        }
    }

    #[test]
    fn the_gate_refuses_an_argument_it_does_not_know_before_it_runs_anything() {
        let error = run(&arguments(&["--everything"])).expect_err("refused");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("`--everything`"), "{error}");
    }

    #[test]
    fn the_lint_list_is_read_with_underscores_and_without_its_headings() {
        let known = universe();
        assert_eq!(known.default_level("dead_code"), Level::Warn);
        assert_eq!(
            known.default_level("clippy::too_many_arguments"),
            Level::Warn
        );
        assert_eq!(known.default_level("no_such_lint"), Level::Allow);
        assert!(known.holds("unused", "unused_variables"));
        assert!(known.holds("clippy::pedantic", "clippy::float_cmp"));
        assert!(!known.holds("clippy::pedantic", "clippy::panic"));
        assert!(known.knows("clippy::pedantic") && known.knows("missing_docs"));
        assert!(!known.knows("warnings") && !known.knows("name") && !known.knows("-W"));
        Universe::read("Lint checks provided by rustc:\n").expect_err("no lint at all");
    }

    #[test]
    fn a_final_setting_the_toolchain_does_not_know_is_named() {
        let unknown_names = unknown(&final_regime(), &universe());
        assert_eq!(
            unknown_names.len(),
            2,
            "neither unexpected_cfgs nor clippy::module_name_repetitions is in the fixture: {unknown_names:#?}"
        );
        assert!(
            unknown_names
                .iter()
                .all(|violation| !violation.contains("rustdoc::")),
            "rustdoc's lints are not the toolchain list's: {unknown_names:#?}"
        );
    }

    #[test]
    fn a_compiler_message_is_read_into_a_diagnostic_about_a_repository_file() {
        let output = [
            r#"{"reason":"compiler-artifact","target":{"src_path":"/w/crates/core/src/lib.rs"}}"#
                .to_owned(),
            message(
                "crates/core/src/lib.rs",
                Some("clippy::panic"),
                Some(("crates/core/src/a.rs", 3)),
            ),
            message("crates/core/src/lib.rs", None, None),
            message(
                "crates/core/src/lib.rs",
                Some("x"),
                Some(("/elsewhere/std/lib.rs", 1)),
            ),
            message(
                "../outside/src/lib.rs",
                Some("x"),
                Some(("/w/crates/core/src/a.rs", 1)),
            ),
        ]
        .join("\n");
        let read = diagnostics(&output, "/w/").expect("the output is read");
        assert_eq!(read.len(), 3, "{read:#?}");
        let first = read.first().expect("a diagnostic");
        assert_eq!(first.crate_root, "crates/core/src/lib.rs");
        assert_eq!(first.lint.as_deref(), Some("clippy::panic"));
        assert_eq!(first.location.describe(), "crates/core/src/a.rs:3:3");
        assert_eq!((first.location.start, first.location.end), (30, 35));
        assert_eq!(first.level, "warning");
        let crate_wide = read.get(1).expect("a crate-wide diagnostic");
        assert_eq!(crate_wide.lint, None);
        assert_eq!(crate_wide.location.describe(), "crates/core/src/lib.rs");
        assert_eq!(crate_wide.describe(), "crates/core/src/lib.rs: it says so");
        let outside = read.get(2).expect("a diagnostic from outside");
        assert_eq!(outside.crate_root, "../outside/src/lib.rs");
        assert_eq!(outside.location.file, "crates/core/src/a.rs");
    }

    #[test]
    fn a_compiler_message_this_gate_cannot_read_is_an_error() {
        diagnostics(r#"{"reason":"compiler-message","#, PREFIX).expect_err("not JSON");
        diagnostics(
            r#"{"reason":"compiler-message","target":{"src_path":"/w/a.rs"}}"#,
            PREFIX,
        )
        .expect_err("no diagnostic");
        let without_line =
            message("a.rs", Some("x"), Some(("a.rs", 1))).replace(r#""line_start":1,"#, "");
        diagnostics(&without_line, PREFIX).expect_err("no line");
        let negative = message("a.rs", Some("x"), Some(("a.rs", 1)))
            .replace(r#""line_start":1"#, r#""line_start":-1"#);
        diagnostics(&negative, PREFIX).expect_err("a negative line");
    }

    #[test]
    fn a_path_is_named_from_the_root_and_a_path_outside_it_is_none() {
        assert_eq!(
            repository_path("/w/a/b.rs", PREFIX).as_deref(),
            Some("a/b.rs")
        );
        assert_eq!(
            repository_path("a\\b.rs", PREFIX).as_deref(),
            Some("a/b.rs")
        );
        assert_eq!(repository_path("/v/a.rs", PREFIX), None);
        assert!(inside("a/b/c.rs", "a/b") && inside("a/b", "a/b") && inside("x.rs", ""));
        assert!(!inside("a/bc.rs", "a/b"));
        assert!(root_prefix(std::path::Path::new("/w")).ends_with("w/"));
    }

    #[test]
    fn a_finding_is_counted_once_and_only_where_the_regime_sets_its_lint() {
        let diagnostic = |crate_root: &str, lint: Option<&str>, level: &str| Diagnostic {
            crate_root: crate_root.to_owned(),
            lint: lint.map(str::to_owned),
            level: level.to_owned(),
            message: "it says so".to_owned(),
            location: finding("crates/core/src/a.rs", 4, "unused").location,
        };
        let core = "crates/core/src/lib.rs";
        let measured = Measurement::new(
            vec![
                diagnostic(core, Some("clippy::panic"), "warning"),
                diagnostic(core, Some("clippy::panic"), "warning"),
                diagnostic(
                    core,
                    Some("clippy::missing_docs_in_private_items"),
                    "warning",
                ),
                diagnostic(
                    "xtask/src/lib.rs",
                    Some("clippy::missing_docs_in_private_items"),
                    "warning",
                ),
                diagnostic("xtask/src/lib.rs", Some("clippy::float_cmp"), "warning"),
                diagnostic(core, None, "warning"),
                diagnostic(core, None, "note"),
            ],
            &final_regime(),
            &universe(),
        );
        let lints: Vec<&str> = measured
            .findings
            .iter()
            .map(|found| found.lint.as_str())
            .collect();
        assert_eq!(
            lints,
            [
                "clippy::float_cmp",
                "clippy::missing_docs_in_private_items",
                "clippy::panic"
            ]
        );
        assert_eq!(measured.ledger.total(), 3);
        assert_eq!(measured.refusals.len(), 1, "{:#?}", measured.refusals);
        assert_eq!(
            measured.ledger.groups.get("clippy::float_cmp"),
            Some(&BTreeSet::from(["clippy::pedantic".to_owned()]))
        );
        assert!(!measured.ledger.groups.contains_key("clippy::panic"));
    }

    #[test]
    fn the_final_table_is_read_by_scope_with_every_name_qualified_by_its_tool() {
        let regime = final_regime();
        let core = Scope::Root("crates/core/src/lib.rs".to_owned());
        assert_eq!(
            regime.get(&Scope::Workspace, "unused"),
            Some(&Setting {
                level: Level::Deny,
                priority: -1,
                check_cfg: Vec::new()
            })
        );
        assert_eq!(
            regime.get(&Scope::Workspace, "rustdoc::bare_urls"),
            Some(&Setting::plain(Level::Deny))
        );
        assert_eq!(
            regime.get(&core, "clippy::float_cmp"),
            Some(&Setting::plain(Level::Forbid))
        );
        assert_eq!(
            regime
                .get(&Scope::Workspace, "unexpected_cfgs")
                .map(Setting::render)
                .as_deref(),
            Some(r#"{ level = "deny", check-cfg = ["cfg(docsrs)", "cfg(kani)"] }"#)
        );
        assert_eq!(regime.roots().count(), 2);
        assert_eq!(regime.entries().count(), 10);
    }

    #[test]
    fn a_final_table_holding_anything_but_lint_settings_is_refused() {
        for (text, reason) in [
            ("stray = \"deny\"\n", "outside a lint table"),
            ("[package]\n", "is not a lint table"),
            (
                "[workspace.lints.mine]\nx = \"deny\"\n",
                "is not a lint tool",
            ),
            (
                "[workspace.lints.rust]\nx = \"loud\"\n",
                "is not a lint level",
            ),
            ("[workspace.lints.rust]\nx\n", "is not `lint = setting`"),
            (
                "[workspace.lints.rust]\nx = \"deny\"\nx = \"warn\"\n",
                "set twice",
            ),
        ] {
            let error = Regime::read(text, Form::Final).expect_err(text);
            assert!(error.0.contains(reason), "{text:?}: {error}");
        }
    }

    #[test]
    fn a_manifest_is_read_for_its_workspace_lint_tables_alone() {
        let manifest = "[workspace]\nmembers = [\n  \"a\",\n]\n\n[workspace.lints.clippy]\npedantic = { level = \"warn\", priority = -1 }\n\n[roots.\"a.rs\".clippy]\npanic = \"deny\"\n\n[profile.dev]\ndebug = 1\n";
        let regime = Regime::read(manifest, Form::Manifest).expect("a manifest");
        assert_eq!(regime.entries().count(), 1);
        assert_eq!(
            regime
                .get(&Scope::Workspace, "clippy::pedantic")
                .map(Setting::render)
                .as_deref(),
            Some(r#"{ level = "warn", priority = -1 }"#)
        );
        assert_eq!(section("roots.\"a.rs\".clippy", Form::Manifest), Ok(None));
    }

    #[test]
    fn an_array_taplo_spreads_over_lines_is_read_as_the_one_line_it_would_have_been() {
        let manifest = "[workspace.lints.rust]\nunexpected_cfgs = { level = \"deny\", check-cfg = [\n  \"cfg(docsrs)\", # docs.rs\n  \"cfg(kani)\",\n] }\nunused = \"deny\"\n";
        let regime = Regime::read(manifest, Form::Manifest).expect("a manifest");
        assert_eq!(
            regime
                .get(&Scope::Workspace, "unexpected_cfgs")
                .map(Setting::render)
                .as_deref(),
            Some(r#"{ level = "deny", check-cfg = ["cfg(docsrs)", "cfg(kani)"] }"#)
        );
        assert!(
            regime.get(&Scope::Workspace, "unused").is_some(),
            "the line after the array is a line of its own"
        );
        let error = Regime::read(
            "[workspace.lints.rust]\nx = [\n\"deny\"]\ny = 3\n",
            Form::Final,
        )
        .expect_err("a list is no setting");
        assert!(error.0.starts_with("line 2:"), "{error}");
    }

    #[test]
    fn a_setting_is_a_level_or_an_inline_table_holding_one() {
        assert_eq!(
            Setting::read("\"forbid\""),
            Ok(Setting::plain(Level::Forbid))
        );
        assert_eq!(Setting::plain(Level::Warn).render(), "\"warn\"");
        for (value, reason) in [
            ("3", "neither a level nor an inline table"),
            ("{ priority = -1 }", "names no lint level"),
            ("{ level = \"deny\", shade = 1 }", "not a field"),
            ("{ level = \"deny\", priority = high }", "not a number"),
            (
                "{ level = \"deny\", check-cfg = 3 }",
                "not a list of strings",
            ),
            ("{ level }", "not `name = value`"),
        ] {
            let error = Setting::read(value).expect_err(value);
            assert!(error.0.contains(reason), "{value}: {error}");
        }
    }

    #[test]
    fn the_arguments_set_the_workspace_in_cargos_order_then_the_roots_then_the_cap() {
        assert_eq!(
            final_regime().clippy_arguments(),
            [
                "--deny=clippy::pedantic",
                "--deny=unused",
                "--allow=clippy::module_name_repetitions",
                "--deny=clippy::panic",
                "--deny=missing_docs",
                "--deny=unexpected_cfgs",
                "--deny=clippy::float_cmp",
                "--deny=clippy::missing_docs_in_private_items",
                "--cap-lints=warn",
                "--check-cfg=cfg(docsrs)",
                "--check-cfg=cfg(kani)",
            ]
        );
    }

    #[test]
    fn a_lint_only_a_root_sets_counts_in_that_root_alone() {
        let regime = final_regime();
        let known = universe();
        assert_eq!(regime.workspace_level("clippy::panic", &known), Level::Deny);
        assert_eq!(
            regime.workspace_level("clippy::float_cmp", &known),
            Level::Deny
        );
        assert_eq!(
            regime.workspace_level("clippy::too_many_arguments", &known),
            Level::Warn
        );
        assert_eq!(
            Regime::default().workspace_level("dead_code", &known),
            Level::Warn
        );
        let private = "clippy::missing_docs_in_private_items";
        assert!(regime.counts(private, "crates/core/src/lib.rs", &known));
        assert!(regime.counts(private, "crates/facade/src/lib.rs", &known));
        assert!(!regime.counts(private, "xtask/src/lib.rs", &known));
        assert!(regime.counts("clippy::float_cmp", "xtask/src/lib.rs", &known));
        assert!(regime.counts("clippy::too_many_arguments", "xtask/src/lib.rs", &known));
    }

    #[test]
    fn a_crate_roots_lint_attributes_are_read_as_rustc_reads_them() {
        let source = "//! Documentation ending in a bracket [`x`]\n//! and in a parenthesis (y)\n\n#![no_std]\n#![cfg_attr(docsrs, feature(doc_cfg))]\n// #![deny(clippy::commented)]\n#![forbid(\n    clippy::float_cmp,\n    clippy::print_stdout,\n)]\n#![allow(clippy::lenient, reason = \"why\")]\n\nmod inner {\n    #![deny(clippy::inner)]\n}\n";
        let read = root_attributes(source).expect("the source lexes");
        let expected: BTreeMap<String, Setting> = [
            ("clippy::float_cmp", Level::Forbid),
            ("clippy::lenient", Level::Allow),
            ("clippy::print_stdout", Level::Forbid),
        ]
        .into_iter()
        .map(|(lint, level)| (lint.to_owned(), Setting::plain(level)))
        .collect();
        assert_eq!(read, expected);
        root_attributes("#![deny(clippy::a)]\n#![warn(clippy::a)]\n").expect_err("set twice");
        root_attributes("#![deny(clippy::a) x]\n").expect_err("not closed");
        root_attributes("#![deny(clippy::a\n").expect_err("does not lex");
    }

    #[test]
    fn a_clippy_configuration_is_read_with_its_lists_as_sets() {
        let text = "# A comment.\nthreshold = 4 # trailing\nlist = [\n  \"b\",\n  \"a\", # a comment\n]\nbans = [\n  { path = \"x::y\", reason = \"why, and how\" },\n]\n";
        let read = configuration(text).expect("a configuration");
        assert_eq!(read.get("threshold"), Some(&Value::Scalar("4".to_owned())));
        assert_eq!(read.get("list"), Some(&Value::read(r#"[ "a","b" ]"#)));
        assert_eq!(
            read.get("bans"),
            Some(&Value::List(BTreeSet::from([
                r#"{path="x::y",reason="why, and how"}"#.to_owned()
            ])))
        );
        configuration("x = [\n").expect_err("unclosed");
        configuration("x = 1\nx = 2\n").expect_err("set twice");
        configuration("x\n").expect_err("not an assignment");
    }

    #[test]
    fn the_toml_this_gate_reads_is_split_outside_strings_lists_and_tables() {
        assert_eq!(
            split_outside(r#"a, "b, c", [d, e], { f = g, h }"#, ','),
            ["a", r#" "b, c""#, " [d, e]", " { f = g, h }"]
        );
        assert_eq!(
            key_segments(r#"roots."a/b.rs".clippy"#),
            Some(vec![
                "roots".to_owned(),
                "a/b.rs".to_owned(),
                "clippy".to_owned()
            ])
        );
        assert_eq!(key_segments("a b"), None);
        assert_eq!(key_segments(r#""a\"b""#), None);
        assert_eq!(assignment("a = b = c"), None);
        assert_eq!(assignment(r#""a" = "=""#), Some(("a".to_owned(), r#""=""#)));
        assert_eq!(string(r#""a"b""#), None);
        assert_eq!(
            strings(r#"["a", "b",]"#),
            Some(vec!["a".to_owned(), "b".to_owned()])
        );
        assert_eq!(strings("a"), None);
        assert_eq!(compact(r#"{ a = "b c" }"#), r#"{a="b c"}"#);
        assert!(unclosed("[ { ") && !unclosed(r#"[ "]" ]"#));
    }

    #[test]
    fn ledger_rejects_an_unrepresentable_total() {
        let text = format!(
            r#"[files."a.rs"]
"clippy::panic" = {}
[files."b.rs"]
"clippy::panic" = 1
"#,
            usize::MAX
        );
        let error = Ledger::read(&text).expect_err("the two counts overflow");
        assert!(error.to_string().contains("exceeds the host range"));
        let boundary = format!(
            r#"[files."a.rs"]
"clippy::panic" = {}
"#,
            usize::MAX
        );
        assert_eq!(
            Ledger::read(&boundary).expect("the maximum fits").total(),
            usize::MAX
        );
    }

    #[test]
    fn a_ledger_counts_by_file_and_reads_a_debt_by_scope_and_group() {
        let counted = ledger(
            &[
                ("crates/core/src/a.rs", "clippy::float_cmp", 2),
                ("crates/core/src/a.rs", "clippy::panic", 1),
                ("crates/core-extra/src/b.rs", "clippy::float_cmp", 4),
                ("xtask/src/c.rs", "clippy::panic", 3),
            ],
            &[("clippy::float_cmp", "clippy::pedantic")],
        );
        let core = Scope::Root("crates/core/src/lib.rs".to_owned());
        assert_eq!(counted.total(), 10);
        assert_eq!(counted.totals().get("clippy::panic"), Some(&4));
        assert_eq!(counted.count("xtask/src/c.rs", "clippy::panic"), 3);
        assert_eq!(counted.count("xtask/src/c.rs", "clippy::float_cmp"), 0);
        assert_eq!(counted.debt(&Scope::Workspace, "clippy::pedantic"), 6);
        assert_eq!(counted.debt(&core, "clippy::pedantic"), 2);
        assert_eq!(counted.debt(&core, "clippy::panic"), 1);
        assert_eq!(counted.debt(&Scope::Workspace, "clippy::nursery"), 0);
        let fewer = ledger(&[("xtask/src/c.rs", "clippy::panic", 1)], &[]);
        assert_eq!(fewer.fallen(&counted), 4);
        assert_eq!(counted.fallen(&fewer), 0);
    }

    #[test]
    fn a_ledger_reads_back_what_it_writes() {
        let counted = ledger(
            &[
                ("a/b.rs", "clippy::panic", 2),
                ("a/b.rs", "unused_qualifications", 1),
                ("c.rs", "clippy::float_cmp", 5),
            ],
            &[
                ("clippy::float_cmp", "clippy::pedantic"),
                ("clippy::float_cmp", "clippy::all"),
            ],
        );
        let written = counted.render();
        assert!(
            written.starts_with("# SPDX-FileCopyrightText: "),
            "{written}"
        );
        assert!(
            written.contains("\n[files.\"a/b.rs\"]\n\"clippy::panic\" = 2\n"),
            "{written}"
        );
        assert_eq!(Ledger::read(&written), Ok(counted));
        for (text, reason) in [
            ("\"x\" = 1\n", "outside a table"),
            ("[counts]\n", "not a table of the ledger"),
            ("[files.\"a\"]\n\"x\" = many\n", "not a count"),
            ("[files.\"a\"]\n\"x\" = 1\n\"x\" = 2\n", "written twice"),
            ("[groups]\n\"x\" = 1\n", "not a list of groups"),
            ("[groups]\nx\n", "not `name = value`"),
        ] {
            let error = Ledger::read(text).expect_err(text);
            assert!(error.0.contains(reason), "{text:?}: {error}");
        }
    }

    #[test]
    fn a_ceiling_is_one_count_after_its_comments() {
        assert_eq!(ceiling("# SPDX\n#\n\n3122\n"), Ok(3122));
        ceiling("# nothing\n").expect_err("no count");
        ceiling("1\n2\n").expect_err("two counts");
        ceiling("many\n").expect_err("not a count");
    }

    #[test]
    fn a_rise_names_every_place_its_count_is_made_of_and_a_fall_is_no_violation() {
        let findings = vec![
            finding("a.rs", 3, "clippy::panic"),
            finding("a.rs", 9, "clippy::panic"),
            finding("b.rs", 1, "clippy::panic"),
        ];
        let recorded = ledger(
            &[("a.rs", "clippy::panic", 1), ("b.rs", "clippy::panic", 2)],
            &[],
        );
        let measured = Measurement {
            ledger: Ledger::tally(&findings, &final_regime(), &universe()),
            findings,
            refusals: Vec::new(),
        };
        let violations = ratchet(&measured, &recorded);
        assert_eq!(violations.len(), 1, "{violations:#?}");
        let violation = violations.first().expect("a violation");
        assert!(
            violation.starts_with("a.rs: 2 finding(s) of `clippy::panic` where the ledger holds 1"),
            "{violation}"
        );
        assert!(
            violation.contains("\n  a.rs:3:1: clippy::panic: it says so")
                && violation.contains("\n  a.rs:9:1:"),
            "{violation}"
        );
    }

    #[test]
    fn a_blessing_takes_a_move_between_files_and_refuses_a_rise() {
        let recorded = ledger(&[("a.rs", "clippy::panic", 2), ("b.rs", "unused", 1)], &[]);
        let moved = ledger(&[("c.rs", "clippy::panic", 2)], &[]);
        assert_eq!(refusals(&moved, &recorded, Some(3)), Vec::<String>::new());
        let risen = ledger(&[("a.rs", "clippy::panic", 3)], &[]);
        let refused = refusals(&risen, &recorded, Some(3));
        assert_eq!(refused.len(), 1, "{refused:#?}");
        let new_lint = ledger(&[("a.rs", "clippy::todo", 1)], &[]);
        assert_eq!(refusals(&new_lint, &recorded, None).len(), 1);
        assert_eq!(
            refusals(&moved, &recorded, Some(1)).len(),
            1,
            "above the ceiling"
        );
    }

    #[test]
    fn a_group_the_toolchain_moved_a_lint_into_is_drift() {
        let recorded = ledger(
            &[("a.rs", "clippy::x", 1), ("a.rs", "clippy::y", 1)],
            &[("clippy::x", "clippy::nursery")],
        );
        let same = recorded.clone();
        assert_eq!(drift(&same, &recorded), Vec::<String>::new());
        let moved = ledger(
            &[("a.rs", "clippy::x", 1), ("b.rs", "clippy::z", 1)],
            &[
                ("clippy::x", "clippy::pedantic"),
                ("clippy::z", "clippy::nursery"),
            ],
        );
        assert_eq!(drift(&moved, &recorded).len(), 1);
    }

    #[test]
    fn a_lint_setting_moves_once_it_has_no_debt_and_only_then() {
        let final_regime = Regime::read("[workspace.lints.clippy]\npanic = \"deny\"\ntodo = \"deny\"\nunwrap_used = \"deny\"\n\n[roots.\"c/src/lib.rs\".clippy]\nfloat_cmp = \"forbid\"\n", Form::Final).expect("final");
        let real = Regime::read("[workspace.lints.clippy]\npanic = \"deny\"\nunwrap_used = \"warn\"\nexpect_used = \"warn\"\nmissing_errors_doc = \"allow\"\n", Form::Manifest).expect("real");
        let owed = ledger(
            &[
                ("x.rs", "clippy::todo", 1),
                ("x.rs", "clippy::missing_errors_doc", 1),
                ("c/src/a.rs", "clippy::float_cmp", 1),
            ],
            &[],
        );
        assert_eq!(regime_promotions(&final_regime, &real, &owed), ["`clippy::unwrap_used` has no debt left in docs/strictness/clippy.toml: write `unwrap_used = \"deny\"` in the [workspace.lints.clippy] of Cargo.toml".to_owned(), "the [workspace.lints] of Cargo.toml sets `clippy::expect_used` to \"warn\", which is not the final setting, and nothing it governs has debt left in docs/strictness/clippy.toml: remove it, or set it in xtask/strict/lints.toml".to_owned(), "the [workspace.lints] of Cargo.toml sets `clippy::unwrap_used` to \"warn\", which is not the final setting, and nothing it governs has debt left in docs/strictness/clippy.toml: write `unwrap_used = \"deny\"` in the [workspace.lints.clippy] of Cargo.toml".to_owned()]);
        let paid = ledger(&[("x.rs", "clippy::todo", 1)], &[]);
        let due = regime_promotions(&final_regime, &real, &paid);
        assert!(
            due.iter().any(|violation| violation
                .ends_with("name `clippy::float_cmp` in a `#![forbid(...)]` of c/src/lib.rs")),
            "{due:#?}"
        );
        assert!(
            due.iter()
                .any(|violation| violation.contains("`clippy::missing_errors_doc` to \"allow\"")),
            "{due:#?}"
        );
    }

    #[test]
    fn a_clippy_setting_moves_once_the_lints_it_governs_have_no_debt() {
        let final_configuration = configuration("too-many-lines-threshold = 80\nmax-fn-params-bools = 1\nsame = 1\nunknown-key = 2\ndisallowed-types = [\"a\", \"b\"]\ndisallowed-methods = [\"m\"]\n").expect("final");
        let real = configuration("too-many-lines-threshold = 250\nsame = 1\nunknown-key = 3\ndisallowed-types = [\"a\"]\ndisallowed-methods = [\"n\"]\nleft-behind = true\n").expect("real");
        let owed = ledger(
            &[
                ("a.rs", "clippy::too_many_lines", 1),
                ("a.rs", "clippy::disallowed_types", 1),
            ],
            &[],
        );
        assert_eq!(governed_debt("too-many-lines-threshold", &owed), Some(1));
        assert_eq!(governed_debt("unknown-key", &owed), None);
        let violations = configuration_promotions(&final_configuration, &real, &owed);
        assert_eq!(violations.len(), 4, "{violations:#?}");
        assert!(
            violations.iter().any(|violation| violation
                .starts_with("clippy.toml's `disallowed-methods` holds `\"n\"`,")),
            "{violations:#?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.starts_with("`max-fn-params-bools` governs nothing")),
            "{violations:#?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.starts_with("`unknown-key` differs")),
            "{violations:#?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.starts_with("clippy.toml sets `left-behind`")),
            "{violations:#?}"
        );
    }

    #[test]
    fn a_check_holds_the_ratchet_the_ceiling_and_the_promotions_together() {
        let findings = vec![finding("a.rs", 1, "clippy::panic")];
        let measured = Measurement {
            ledger: Ledger::tally(&findings, &final_regime(), &universe()),
            findings,
            refusals: Vec::new(),
        };
        let recorded = ledger(
            &[("a.rs", "clippy::panic", 1), ("b.rs", "clippy::panic", 1)],
            &[],
        );
        assert_eq!(
            check(&settled(Some(recorded.clone()), Some(2)), &measured).expect("checked"),
            Vec::<String>::new()
        );
        let violations =
            check(&settled(Some(recorded.clone()), Some(1)), &measured).expect("checked");
        assert_eq!(violations.len(), 1, "{violations:#?}");
        check(&settled(None, Some(1)), &measured).expect_err("no ledger");
        check(&settled(Some(recorded), None), &measured).expect_err("no ceiling");
    }

    #[test]
    fn a_blessing_writes_the_ledger_and_its_ceiling_together_or_neither() {
        let scratch = Scratch::new("strict-bless", &[]).expect("a scratch directory");
        let findings = vec![
            finding("a.rs", 1, "clippy::panic"),
            finding("a.rs", 2, "clippy::float_cmp"),
        ];
        let measured = Measurement {
            ledger: Ledger::tally(&findings, &final_regime(), &universe()),
            findings,
            refusals: Vec::new(),
        };
        let lower = ledger(&[("a.rs", "clippy::panic", 1)], &[]);
        let refused =
            bless(scratch.path(), &settled(Some(lower), Some(1)), &measured).expect("judged");
        assert_eq!(refused.len(), 2, "{refused:#?}");
        fs::metadata(scratch.path().join(LEDGER)).expect_err("nothing was written");
        let promoted = bless(scratch.path(), &settled(None, None), &measured).expect("blessed");
        assert!(promoted.is_empty(), "{promoted:#?}");
        let written = fs::read_to_string(scratch.path().join(LEDGER)).expect("the ledger");
        assert_eq!(Ledger::read(&written), Ok(measured.ledger));
        let held = fs::read_to_string(scratch.path().join(CEILING)).expect("the ceiling");
        assert_eq!(ceiling(&held), Ok(2));
    }

    #[test]
    fn the_findings_in_named_paths_are_listed_and_a_path_naming_nothing_is_an_error() {
        let root = workspace_root().expect("the workspace root");
        let prefix = root_prefix(&root);
        let findings = vec![
            finding("xtask/src/strict.rs", 7, "clippy::panic"),
            finding("xtask/Cargo.toml", 1, "clippy::cargo_common_metadata"),
        ];
        let listed =
            named(&root, &prefix, &["./xtask/src/".to_owned()], &findings).expect("listed");
        assert_eq!(
            listed,
            ["xtask/src/strict.rs:7:1: clippy::panic: it says so"]
        );
        let absolute = format!("{prefix}xtask/Cargo.toml");
        assert_eq!(
            named(&root, &prefix, &[absolute], &findings)
                .expect("listed")
                .len(),
            1
        );
        let missing = named(
            &root,
            &prefix,
            &["xtask/no-such-file.rs".to_owned()],
            &findings,
        )
        .expect_err("names nothing");
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
        let outside =
            named(&root, &prefix, &["/elsewhere/a.rs".to_owned()], &findings).expect_err("outside");
        assert_eq!(outside.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn the_tables_of_a_tree_without_them_are_an_error_and_an_unwritten_ledger_is_none() {
        let empty = Scratch::new("strict-empty", &[]).expect("a scratch directory");
        Tables::read(empty.path()).expect_err("no final table");
        let tree = Scratch::new(
            "strict-tree",
            &[
                (
                    "xtask/strict/lints.toml",
                    "[roots.\"c/lib.rs\".clippy]\npanic = \"deny\"\n",
                ),
                ("c/lib.rs", "#![deny(clippy::panic)]\n"),
                ("Cargo.toml", "[workspace]\n"),
                ("xtask/strict/clippy.toml", "a = 1\n"),
                ("clippy.toml", "a = 1\n"),
            ],
        )
        .expect("a scratch directory");
        let tables = Tables::read(tree.path()).expect("the tables");
        assert_eq!((&tables.ledger, tables.ceiling), (&None, None));
        assert_eq!(tables.real_regime, tables.final_regime);
        assert_eq!(tables.promotions(&Ledger::default()), Vec::<String>::new());
    }

    #[test]
    fn the_final_configuration_holds_every_governed_setting() {
        let root = workspace_root().expect("the workspace root");
        let tables = Tables::read(&root).expect("the tables are readable");
        let absent: Vec<&str> = super::GOVERNED
            .iter()
            .map(|&(key, _)| key)
            .filter(|key| !tables.final_configuration.contains_key(*key))
            .collect();
        assert_eq!(absent, Vec::<&str>::new());
    }

    #[test]
    fn this_tree_holds_every_setting_without_debt_and_its_ledger_at_its_ceiling() {
        let root = workspace_root().expect("the workspace root");
        let tables = Tables::read(&root).expect("the tables are readable");
        let recorded = tables.ledger.as_ref().expect("the ledger is committed");
        assert_eq!(
            Some(recorded.total()),
            tables.ceiling,
            "{LEDGER} and {CEILING}"
        );
        let violations = tables.promotions(recorded);
        assert!(violations.is_empty(), "{violations:#?}");
    }
}
