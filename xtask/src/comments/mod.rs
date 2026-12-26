// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `comments` gate: code says what it does in its names and its documentation, and nowhere beside it.
//!
//! Every language this repository writes code in keeps one policy (`docs/design/comments.md`).
//! A source file carries its SPDX header, the documentation its language's documentation tool reads, and the few lines a tool reads as directives; any other comment is refused.
//! What such a comment says belongs in a name, in the documentation of the item it is about, in the message of an assertion, or in `docs/decisions/`.
//!
//! The tree does not hold that yet, so the gate is a ratchet.
//! `docs/comment-debt.toml` counts, file by file, the lines that hold a refused comment, and `xtask/ceilings/comment-debt.txt` holds their total.
//! A file whose count rises fails, and so does a file with no row that gains one, a row whose file holds no refused comment any more or is no longer a source the gate reads, a ceiling that is not the ledger's total, a row under `engines/haskell/` or `proofs/`, which carry no debt at all, and a source the gate cannot lex.
//! The SPDX header is kept only as the file's syntax writes it, at the top of the file; a header in any other form is counted as the comments it then is, so a new file written with one fails as a file with no row that gains some.
//! A count that falls and stays above zero passes without a word.
//! `cargo run -p xtask -- comments --bless` only lowers: it writes the lower figures, drops the rows that budget nothing, and lowers the ceiling to their total, and it refuses a file whose count rose above its row, a file with no row that holds a refused comment, and a total above the ceiling.
//!
//! Each language is read by a lexer of its own, which knows where that language's strings, character literals and comments begin and end, and which of its comments are documentation.
//! Rust is the exception: rustc's own rules read it, through `proc-macro2`.
//! Configuration files — TOML, YAML, the `Justfile`, `dune`, Cabal files and the Lake file — are not code and are not read.

mod haskell;
mod header;
mod lean;
mod ocaml;
mod racket;
mod rust;
mod scan;
mod shell;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::Path;

use crate::process;
use crate::shared::{self, Gate};
use crate::write;

/// The name this gate is invoked by.
const NAME: &str = "comments";

/// The `comments` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: NAME,
    purpose: "no source file gains a comment other than its documentation, its SPDX header and a directive a tool reads",
    reference: "docs/design/comments.md",
    run,
};

/// Where the debt is counted, file by file.
const LEDGER: &str = "docs/comment-debt.toml";

/// Where the ledger's total is held.
const CEILING: &str = "xtask/ceilings/comment-debt.txt";

/// The directories whose files carry no comment debt, and never have a row.
const DEBT_FREE: [&str; 2] = ["engines/haskell/", "proofs/"];

/// The file names this gate reads, as git pathspecs.
const PATHSPECS: [&str; 7] = ["*.rs", "*.ml", "*.mli", "*.rkt", "*.hs", "*.lean", "*.sh"];

/// A language whose comments this gate reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Language {
    /// Rust, `.rs`.
    Rust,
    /// OCaml, `.ml` and `.mli`.
    OCaml,
    /// Racket, `.rkt`.
    Racket,
    /// Haskell, `.hs`.
    Haskell,
    /// Lean 4, `.lean`.
    Lean,
    /// POSIX shell, `.sh`.
    Shell,
}

const LANGUAGE_COUNT: usize = 6;

impl Language {
    unit_variants!(pub const ALL: LANGUAGE_COUNT = [Rust, OCaml, Racket, Haskell, Lean, Shell]);

    /// The language of the file at `path`, by its extension, or `None` for a file this gate does not read.
    #[must_use]
    pub fn of(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path);
        match name.rsplit_once('.').map(|(_, extension)| extension) {
            Some("rs") => Some(Self::Rust),
            Some("ml" | "mli") => Some(Self::OCaml),
            Some("rkt") => Some(Self::Racket),
            Some("hs") => Some(Self::Haskell),
            Some("lean") => Some(Self::Lean),
            Some("sh") => Some(Self::Shell),
            _ => None,
        }
    }

    /// The language's name in a report.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::OCaml => "ocaml",
            Self::Racket => "racket",
            Self::Haskell => "haskell",
            Self::Lean => "lean",
            Self::Shell => "shell",
        }
    }
}

/// What reading one source found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// Whether the source opens with its syntax's SPDX header.
    pub header: bool,
    /// The one-based number of every line holding a comment the policy refuses, ascending.
    pub refused: Vec<usize>,
}

/// Why a source could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable {
    /// The one-based line where what was left open opened.
    pub line: usize,
    /// What was left open, as a phrase: `an unterminated string`.
    pub what: &'static str,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.what)
    }
}

/// Read `source` as `language`: whether it opens with its header, and which lines hold a comment the policy refuses.
///
/// A line counts once however many refused comments it holds, and a line of a block comment holding nothing but whitespace does not count.
/// A comment inside the header is the header's.
///
/// # Errors
///
/// Where `source` stops lexing as `language`: a string, a comment or another literal left open, or text rustc does not accept.
pub fn read(language: Language, source: &str) -> Result<Reading, Unreadable> {
    let header = header::span(language, source);
    let ranges = match language {
        Language::Rust => rust::refused(source),
        Language::OCaml => ocaml::refused(source),
        Language::Racket => racket::refused(source),
        Language::Haskell => haskell::refused(source),
        Language::Lean => lean::refused(source),
        Language::Shell => shell::refused(source),
    }
    .map_err(|error| Unreadable {
        line: line_of(source, error.at),
        what: error.what,
    })?;
    Ok(Reading {
        header: header.is_some(),
        refused: lines(source, &ranges, header.as_ref()),
    })
}

/// The text of every comment in `source`, documentation included, each on its own line of the source.
///
/// The directives that a tool reads in a shell script are no prose, so their lines are blank.
///
/// # Errors
///
/// Where `source` stops lexing as `language`.
pub fn text(language: Language, source: &str) -> Result<String, Unreadable> {
    let ranges = match language {
        Language::Rust => rust::comments(source),
        Language::OCaml => ocaml::comments(source),
        Language::Racket => racket::comments(source),
        Language::Haskell => haskell::comments(source),
        Language::Lean => lean::comments(source),
        Language::Shell => shell::refused(source),
    }
    .map_err(|error| unreadable(source, &error))?;
    let mut kept = vec![false; source.len()];
    for range in ranges {
        if let Some(bytes) = kept.get_mut(range) {
            bytes.fill(true);
        }
    }
    let blank = |(at, character)| {
        if character == '\n' || kept.get(at) == Some(&true) {
            character
        } else {
            ' '
        }
    };
    let text: String = source.char_indices().map(blank).collect();
    Ok(text.lines().flat_map(|line| [line.trim(), "\n"]).collect())
}

/// What opens, continues, or closes a line of a comment, and each marker stands before the ones that it starts with.
const MARKERS: &[&str] = &[
    "//!", "///", "//", "/**", "/*!", "/*", "*/", "/--", "/-!", "/-", "-/", "--", "{-", "-}",
    ";;;", ";;", ";", "#|", "|#", "#", "(**", "(*", "*)", "*",
];

/// A line of a comment without the marker that opens it.
pub(crate) fn unmarked(line: &str) -> &str {
    let line = line.trim_start();
    let text = MARKERS.iter().find_map(|marker| line.strip_prefix(marker));
    text.unwrap_or(line).trim_start()
}

/// Say on which line of `source` a lexer stopped.
fn unreadable(source: &str, error: &scan::Error) -> Unreadable {
    Unreadable {
        line: line_of(source, error.at),
        what: error.what,
    }
}

pub(crate) use lean::Lexemes as LeanLexemes;

/// Where `source`, read as Lean, holds its comments and its literals, for a gate that reads Lean code and nothing written beside it.
///
/// # Errors
///
/// Where `source` stops lexing as Lean: a string, a comment or a quoted name left open.
pub(crate) fn lean_lexemes(source: &str) -> Result<LeanLexemes, Unreadable> {
    lean::lexemes(source).map_err(|error| Unreadable {
        line: line_of(source, error.at),
        what: error.what,
    })
}

/// Racket code tokens with their one-based lines, excluding literals and comments.
pub(crate) fn racket_tokens(source: &str) -> Result<Vec<(usize, &str)>, Unreadable> {
    racket::tokens(source)
        .map_err(|error| Unreadable {
            line: line_of(source, error.at),
            what: error.what,
        })
        .map(|ranges| {
            ranges
                .into_iter()
                .map(|range| {
                    (
                        line_of(source, range.start),
                        source.get(range).unwrap_or_default(),
                    )
                })
                .collect()
        })
}

/// The one-based line the byte at `at` is on.
fn line_of(source: &str, at: usize) -> usize {
    source.get(..at).unwrap_or_default().split('\n').count()
}

/// Every line on which one of `ranges` holds a character that is not whitespace, leaving out whatever lies inside the header.
fn lines(source: &str, ranges: &[Range<usize>], header: Option<&Range<usize>>) -> Vec<usize> {
    let mut found = BTreeSet::new();
    for range in ranges {
        if header.is_some_and(|header| header.start <= range.start && range.end <= header.end) {
            continue;
        }
        let text = source.get(range.clone()).unwrap_or_default();
        for (number, line) in (line_of(source, range.start)..).zip(text.split('\n')) {
            if !line.trim().is_empty() {
                found.insert(number);
            }
        }
    }
    found.into_iter().collect()
}

/// What reading the tree found.
#[derive(Debug, Default)]
struct Census {
    /// The lines of refused comments in every file that holds any.
    debt: BTreeMap<String, usize>,
    /// Every file that does not open with its SPDX header, whose header lines count among its refused comments.
    headless: BTreeSet<String>,
    /// For each language, how many of its files were read and how many lines of refused comments they hold.
    languages: BTreeMap<Language, (usize, usize)>,
    /// Every source that could not be read, and why.
    unreadable: BTreeMap<String, String>,
}

impl Census {
    /// The lines of refused comments in the whole tree.
    fn total(&self) -> usize {
        self.debt.values().sum()
    }

    /// Record what reading the source at `path` found.
    fn record(&mut self, path: &str, language: Language, source: &str) -> io::Result<()> {
        let tally = self.languages.entry(language).or_default();
        tally.0 = tally
            .0
            .checked_add(1)
            .ok_or_else(|| io::Error::other("too many source files"))?;
        match read(language, source) {
            Err(Unreadable { line, what }) => {
                self.unreadable.insert(
                    path.to_owned(),
                    format!(
                        "{path}:{line}: {what}, so the gate cannot tell its comments from its code"
                    ),
                );
            },
            Ok(reading) => {
                if !reading.header {
                    self.headless.insert(path.to_owned());
                }
                let count = reading.refused.len();
                tally.1 = tally
                    .1
                    .checked_add(count)
                    .ok_or_else(|| io::Error::other("too many comment lines"))?;
                if count > 0 {
                    self.debt.insert(path.to_owned(), count);
                }
            },
        }
        Ok(())
    }

    /// One line naming every language's files and debt.
    fn summary(&self) -> String {
        Language::ALL
            .iter()
            .map(|language| {
                let (files, lines) = self.languages.get(language).copied().unwrap_or_default();
                format!(
                    "{name} {lines} line(s) across {files} file(s) read",
                    name = language.name()
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Read every source of the tree this gate reads.
fn census(root: &Path) -> io::Result<Census> {
    let mut census = Census::default();
    for path in process::tracked_paths(root, &PATHSPECS)? {
        let Some(language) = Language::of(&path) else {
            continue;
        };
        let file = root.join(&path);
        if !fs::metadata(&file).is_ok_and(|metadata| metadata.is_file()) {
            continue;
        }
        match String::from_utf8(fs::read(&file)?) {
            Ok(source) => census.record(&path, language, &source)?,
            Err(_) => {
                census.unreadable.insert(
                    path.clone(),
                    format!("{path}: is not UTF-8, so no lexer here can read it"),
                );
            },
        }
    }
    Ok(census)
}

/// The directory of `DEBT_FREE` that `path` is under, if any.
fn debt_free(path: &str) -> Option<&'static str> {
    DEBT_FREE
        .iter()
        .copied()
        .find(|directory| path.starts_with(directory))
}

/// Every way the census breaks the ledger or the ceiling.
fn check(
    census: &Census,
    recorded: &BTreeMap<String, usize>,
    ceiling: Option<usize>,
) -> Vec<String> {
    let mut violations = Vec::new();
    for (path, count) in &census.debt {
        if let Some(directory) = debt_free(path) {
            violations.push(format!(
                "{path}: {count} line(s) hold a comment the policy refuses, under {directory}, which carries no comment debt at all"
            ));
            continue;
        }
        let budget = recorded.get(path).copied().unwrap_or(0);
        if *count > budget {
            let header = if census.headless.contains(path) {
                " Its SPDX header isn't the one docs/design/comments.md gives, and its lines count among these until it is."
            } else {
                ""
            };
            violations.push(format!(
                "{path}: {count} line(s) hold a comment the policy refuses, and {LEDGER} allows {budget}. Say it in a name, in the documentation of what it is about, in an assertion's message or in docs/decisions/, and delete the comment.{header}"
            ));
        }
    }
    for path in recorded.keys() {
        if let Some(directory) = debt_free(path) {
            violations.push(format!(
                "{LEDGER}: has a row for {path}, under {directory}, which carries no comment debt at all"
            ));
        } else if !census.debt.contains_key(path) && !census.unreadable.contains_key(path) {
            violations.push(format!(
                "{LEDGER}: has a row for {path}, which holds no comment the policy refuses or is no longer a source this gate reads, so the row would only let that debt come back; `cargo run -p xtask -- {NAME} --bless` drops it"
            ));
        }
    }
    let total: usize = recorded.values().sum();
    match ceiling {
        Some(ceiling) if ceiling == total => {},
        Some(ceiling) => violations.push(format!(
            "{CEILING}: holds {ceiling}, but {LEDGER} totals {total}; the ceiling is the ledger's total, and `cargo run -p xtask -- {NAME} --bless` lowers the two together"
        )),
        None => violations.push(format!(
            "{CEILING}: holds no ceiling, so nothing bounds {LEDGER}; write its total there"
        )),
    }
    violations
}

/// The ledger and the ceiling `--bless` writes for `measured`, or why it refuses to.
///
/// It only lowers.
/// It writes each file's count where that is no more than the file's row in `recorded`, drops every row whose file is not in `measured`, and writes the ceiling as the new total.
/// It refuses a file whose count is above its row, a file with no row, a file under `DEBT_FREE`, and a total above `ceiling`, and then writes nothing.
fn bless(
    measured: &BTreeMap<String, usize>,
    recorded: &BTreeMap<String, usize>,
    ceiling: Option<usize>,
) -> Result<(String, String), Vec<String>> {
    let mut refusals = Vec::new();
    for (path, count) in measured {
        if let Some(directory) = debt_free(path) {
            refusals.push(format!(
                "{path}: {count} line(s) hold a comment the policy refuses, under {directory}, which carries no comment debt at all, so --bless writes no row for it"
            ));
            continue;
        }
        match recorded.get(path) {
            Some(budget) if count <= budget => {},
            Some(budget) => refusals.push(format!(
                "{path}: {count} line(s) hold a comment the policy refuses, above the {budget} its row in {LEDGER} allows; --bless only lowers a row, so delete the comments that raised it"
            )),
            None => refusals.push(format!(
                "{path}: {count} line(s) hold a comment the policy refuses, and {LEDGER} has no row for it; --bless writes no new row, so delete the comments"
            )),
        }
    }
    let total: usize = measured.values().sum();
    match ceiling {
        Some(ceiling) if total <= ceiling => {},
        Some(ceiling) => refusals.push(format!(
            "the tree holds {total} line(s) of refused comments, above the ceiling of {ceiling} in {CEILING}; --bless only lowers it, so delete the comments that raised it"
        )),
        None => refusals.push(format!(
            "{CEILING} holds no ceiling, and --bless lowers one rather than setting it"
        )),
    }
    if refusals.is_empty() {
        let ledger = render_ledger(measured).map_err(|error| vec![error.to_string()])?;
        let rendered_ceiling = render_ceiling(total).map_err(|error| vec![error.to_string()])?;
        Ok((ledger, rendered_ceiling))
    } else {
        Err(refusals)
    }
}

/// The ledger as `--bless` writes it.
fn render_ledger(measured: &BTreeMap<String, usize>) -> io::Result<String> {
    let mut out = String::new();
    render_ledger_into(&mut out, measured)?;
    Ok(out)
}

fn render_ledger_into<W: fmt::Write + ?Sized>(
    out: &mut W,
    measured: &BTreeMap<String, usize>,
) -> io::Result<()> {
    serialize_ledger(out, measured)
        .map_err(|error| io::Error::other(format!("{LEDGER}: formatting failed: {error}")))
}

fn serialize_ledger<W: fmt::Write + ?Sized>(
    out: &mut W,
    measured: &BTreeMap<String, usize>,
) -> fmt::Result {
    out.write_str(&header::Marker::Hash.header())?;
    out.write_str(concat!(
        "\n",
        "# The comment debt, written by `cargo run -p xtask -- comments --bless` and checked by `cargo run -p xtask -- comments`.\n",
        "#\n",
        "# Every row counts the lines of one source file that hold a comment other than its documentation, its SPDX header and a directive a tool reads (docs/design/comments.md).\n",
        "# A count may fall and never rise, a file with no row may hold no such line, a file that holds none has no row, and the total is xtask/ceilings/comment-debt.txt.\n",
        "# --bless lowers a row, drops a row whose file holds no such line, and writes no row that rose and no new one.\n",
        "# engines/haskell/ and proofs/ never have a row.\n",
        "\n",
        "[files]\n",
    ))?;
    for (path, count) in measured {
        writeln!(out, "\"{path}\" = {count}")?;
    }
    Ok(())
}

/// The ceiling as `--bless` writes it.
fn render_ceiling(total: usize) -> io::Result<String> {
    let mut out = String::new();
    render_ceiling_into(&mut out, total)?;
    Ok(out)
}

fn render_ceiling_into<W: fmt::Write + ?Sized>(out: &mut W, total: usize) -> io::Result<()> {
    serialize_ceiling(out, total)
        .map_err(|error| io::Error::other(format!("{CEILING}: formatting failed: {error}")))
}

fn serialize_ceiling<W: fmt::Write + ?Sized>(out: &mut W, total: usize) -> fmt::Result {
    out.write_str(&header::Marker::Hash.header())?;
    out.write_str(concat!(
        "\n",
        "# The most lines of refused comments the tree may hold: the total of docs/comment-debt.toml.\n",
        "# `cargo run -p xtask -- comments --bless` lowers it, and nothing raises it.\n",
        "\n",
    ))?;
    writeln!(out, "{total}")?;
    Ok(())
}

/// Read the ledger's rows, and say what in it is not a row this gate can read.
///
/// A line written any other way is a finding rather than a line passed over, because a row the reader skipped is a budget the gate would never hold.
fn read_ledger(text: &str) -> (BTreeMap<String, usize>, Vec<String>) {
    let mut rows = BTreeMap::new();
    let mut problems = Vec::new();
    let mut inside = false;
    for (number, line) in (1_usize..).zip(text.lines()) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[files]" && !inside {
            inside = true;
            continue;
        }
        let row = line.split_once('=').and_then(|(key, count)| {
            Some((
                shared::basic_string(key.trim())?,
                match count.trim().parse::<usize>() {
                    Ok(count) => count,
                    Err(_) => return None,
                },
            ))
        });
        match row {
            Some((path, count)) if inside => {
                if rows.insert(path.to_owned(), count).is_some() {
                    problems.push(format!("{LEDGER}:{number}: a second row for {path}"));
                }
            },
            _ => problems.push(format!(
                "{LEDGER}:{number}: `{line}` is not a `\"path\" = count` row under one [files] table"
            )),
        }
    }
    (rows, problems)
}

/// Read the ceiling: the one line of the file that is not blank and not a comment, which is a count.
fn read_ceiling(text: &str) -> Option<usize> {
    let mut values = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let value = match values.next()?.parse() {
        Ok(value) => value,
        Err(_) => return None,
    };
    values.next().is_none().then_some(value)
}

/// Run the gate: read the tree, then check it against the ledger or, with `--bless`, write the ledger.
fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let bless_asked = match arguments {
        [] => false,
        [flag] if flag == "--bless" => true,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{NAME}: expected no argument or `--bless`, got {arguments:?}"),
            ));
        },
    };
    let root = shared::workspace_root()?;
    let census = census(&root)?;
    let ceiling_path = root.join(CEILING);
    let ceiling = if fs::metadata(&ceiling_path).is_ok_and(|metadata| metadata.is_file()) {
        read_ceiling(&fs::read_to_string(&ceiling_path)?)
    } else {
        None
    };
    let ledger_path = root.join(LEDGER);
    let (recorded, problems) =
        if fs::metadata(&ledger_path).is_ok_and(|metadata| metadata.is_file()) {
            read_ledger(&fs::read_to_string(&ledger_path)?)
        } else {
            (BTreeMap::new(), Vec::new())
        };
    println!(
        "{NAME}: {total} line(s) of refused comments in {files} source file(s): {languages}; the ceiling is {ceiling}",
        total = census.total(),
        files = census.debt.len(),
        languages = census.summary(),
        ceiling = ceiling.map_or_else(|| String::from("missing"), |ceiling| ceiling.to_string()),
    );
    if bless_asked {
        if !problems.is_empty() {
            let mut refusals = problems;
            refusals.push(format!(
                "--bless writes nothing while {LEDGER} holds a line that is not a row"
            ));
            return Ok(refusals);
        }
        return blessed(&root, &census, &recorded, ceiling);
    }
    let mut violations: Vec<String> = census.unreadable.values().cloned().collect();
    violations.extend(problems);
    violations.extend(check(&census, &recorded, ceiling));
    Ok(violations)
}

/// Write the lowered ledger and ceiling `--bless` asks for, or report why it may not.
fn blessed(
    root: &Path,
    census: &Census,
    recorded: &BTreeMap<String, usize>,
    ceiling: Option<usize>,
) -> io::Result<Vec<String>> {
    if !census.unreadable.is_empty() {
        let mut refusals: Vec<String> = census.unreadable.values().cloned().collect();
        refusals.push(String::from(
            "--bless writes nothing while a source cannot be read",
        ));
        return Ok(refusals);
    }
    let (ledger, bound) = match bless(&census.debt, recorded, ceiling) {
        Ok(written) => written,
        Err(refusals) => return Ok(refusals),
    };
    write::file(&root.join(LEDGER), ledger.as_bytes())?;
    write::file(&root.join(CEILING), bound.as_bytes())?;
    let dropped = recorded
        .keys()
        .filter(|path| !census.debt.contains_key(*path))
        .count();
    println!(
        "{NAME}: wrote {LEDGER} and {CEILING}: {total} line(s) in {files} file(s), {dropped} row(s) dropped",
        total = census.total(),
        files = census.debt.len(),
    );
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{
        CEILING, Census, LEDGER, Language, bless, blessed, check, line_of, lines, read,
        read_ceiling, read_ledger, render_ceiling, render_ceiling_into, render_ledger,
        render_ledger_into, text, unmarked,
    };
    use crate::write::Scratch;

    /// A ledger of `rows`.
    fn rows(rows: &[(&str, usize)]) -> BTreeMap<String, usize> {
        rows.iter()
            .map(|(path, count)| ((*path).to_owned(), *count))
            .collect()
    }

    /// A census that found `debt`, in files that all open with their header.
    fn measured(debt: &[(&str, usize)]) -> Census {
        Census {
            debt: rows(debt),
            ..Census::default()
        }
    }

    #[test]
    fn a_language_is_known_by_its_extension() {
        assert_eq!(Language::of("crates/a/src/lib.rs"), Some(Language::Rust));
        assert_eq!(
            Language::of("engines/ocaml/lib/num.mli"),
            Some(Language::OCaml)
        );
        assert_eq!(
            Language::of("engines/ocaml/lib/num.ml"),
            Some(Language::OCaml)
        );
        assert_eq!(
            Language::of("engines/racket/main.rkt"),
            Some(Language::Racket)
        );
        assert_eq!(
            Language::of("engines/haskell/src/A.hs"),
            Some(Language::Haskell)
        );
        assert_eq!(Language::of("proofs/lean/A.lean"), Some(Language::Lean));
        assert_eq!(Language::of("scripts/a.sh"), Some(Language::Shell));
        assert_eq!(Language::of("Cargo.toml"), None);
        assert_eq!(Language::of("Justfile"), None);
        assert_eq!(Language::of("a.dir/dune"), None);
        let names: Vec<&str> = Language::ALL
            .iter()
            .map(|language| language.name())
            .collect();
        assert_eq!(
            names,
            ["rust", "ocaml", "racket", "haskell", "lean", "shell"]
        );
    }

    #[test]
    fn a_line_counts_once_and_blank_lines_of_a_comment_not_at_all() {
        let source = "a /* b */ /* c */\n/* d\n\n   \n e */\nf\n";
        assert_eq!(lines(source, &[2..9, 10..17, 18..33], None), [1, 2, 5]);
        assert_eq!(line_of(source, 0), 1);
        assert_eq!(line_of(source, 18), 2);
        assert_eq!(lines(source, &[2..9, 18..33], Some(&(0..18))), [2, 5]);
    }

    #[test]
    fn a_reading_names_the_refused_lines_and_whether_the_header_is_there() {
        let reading = read(Language::Shell, "#!/bin/sh\n# a\necho b # c\n").expect("reads");
        assert!(!reading.header);
        assert_eq!(reading.refused, [2, 3]);
        let error = read(Language::OCaml, "let x = 1\n\n(* open").expect_err("an open comment");
        assert_eq!(error.line, 3);
        assert_eq!(error.to_string(), "line 3: an unterminated comment");
    }

    #[test]
    fn every_language_is_read_by_its_own_lexer() {
        for (language, source, refused) in [
            (Language::Rust, "fn f() {} // a\n", vec![1]),
            (Language::OCaml, "let x = 1 (* a *)\n", vec![1]),
            (Language::Racket, "#lang racket/base\n(f) ; a\n", vec![2]),
            (Language::Haskell, "f = 1 -- a\n", vec![1]),
            (Language::Lean, "def f := 1 -- a\n", vec![1]),
            (Language::Shell, "f # a\n", vec![1]),
        ] {
            let reading = read(language, source).expect("reads");
            assert_eq!(reading.refused, refused, "{language:?}");
            assert!(!reading.header, "{language:?}");
        }
    }

    #[test]
    fn the_text_of_a_comment_keeps_its_line() {
        for (language, source, expected) in [
            (
                Language::Rust,
                "/** a */\nconst B: &str = \"\n// b\n\"; /* c\n  d */ // e",
                "/** a */\n\n\n/* c\nd */ // e\n",
            ),
            (
                Language::OCaml,
                "(** a *)\nlet b = \"\n(* b *)\n\" (* c *)\n",
                "(** a *)\n\n\n(* c *)\n",
            ),
            (
                Language::Racket,
                "#lang racket/base\n;;; a\n(define b \"\n; b\n\") ; c\n",
                "\n;;; a\n\n\n; c\n",
            ),
            (
                Language::Haskell,
                "-- | a\nb = \"\"\"\n-- b\n\"\"\" -- c\n{- | d -}\n",
                "-- | a\n\n\n-- c\n{- | d -}\n",
            ),
            (
                Language::Lean,
                "/-- a -/\ndef b := \"\n-- b\n\" -- c\n",
                "/-- a -/\n\n\n-- c\n",
            ),
            (
                Language::Shell,
                "#!/bin/sh\n# a\necho 'b\n# b\n' # c\n",
                "\n# a\n\n\n# c\n",
            ),
        ] {
            let read = text(language, source);
            assert_eq!(read.as_deref(), Ok(expected), "{language:?}");
        }
    }

    #[test]
    fn a_line_of_a_comment_loses_the_marker_that_opens_it() {
        for line in [
            "//! a", "/// a", "// a", "/** a", "/*! a", "/* a", " * a", ";;; a", ";; a", "; a",
            "#| a", "# a", "(** a", "(* a", "{- a", "-- a", "/-- a", "/-! a", "/- a", " a", "a",
        ] {
            assert_eq!(unmarked(line), "a", "{line}");
        }
        for line in ["*/", "|#", "*)", "-}", "-/", "///", ""] {
            assert_eq!(unmarked(line), "", "{line}");
        }
    }

    #[test]
    fn a_rise_a_new_row_and_a_row_where_debt_is_forbidden_fail() {
        let recorded = rows(&[("a.rs", 3), ("b.ml", 2), ("proofs/lean/X.lean", 1)]);
        let mut census = measured(&[
            ("a.rs", 4),
            ("b.ml", 1),
            ("c.sh", 1),
            ("engines/haskell/A.hs", 2),
        ]);
        census.headless = BTreeSet::from([String::from("c.sh")]);
        let found = check(&census, &recorded, Some(6));
        assert_eq!(found.len(), 4, "{found:#?}");
        assert!(found[0].starts_with("a.rs: 4 line(s)") && found[0].contains("allows 3"));
        assert!(!found[0].contains("SPDX"));
        assert!(found[1].starts_with("c.sh: 1 line(s)") && found[1].contains("allows 0"));
        assert!(found[1].contains("SPDX header isn't the one docs/design/comments.md gives"));
        assert!(
            found[2].starts_with("engines/haskell/A.hs") && found[2].contains("no comment debt")
        );
        assert!(found[3].starts_with(LEDGER) && found[3].contains("proofs/lean/X.lean"));
    }

    #[test]
    fn a_fall_above_zero_passes_and_the_ceiling_is_the_ledgers_total() {
        let recorded = rows(&[("a.rs", 3), ("b.ml", 2)]);
        let fallen = measured(&[("a.rs", 1), ("b.ml", 2)]);
        assert_eq!(check(&fallen, &recorded, Some(5)), Vec::<String>::new());
        let wrong = check(&fallen, &recorded, Some(9));
        assert_eq!(wrong.len(), 1);
        assert!(wrong[0].starts_with(CEILING) && wrong[0].contains("totals 5"));
        let missing = check(&measured(&[]), &rows(&[]), None);
        assert!(missing[0].starts_with(CEILING) && missing[0].contains("no ceiling"));
    }

    #[test]
    fn a_row_whose_file_holds_nothing_or_is_gone_fails_unless_the_file_is_unreadable() {
        let recorded = rows(&[("a.rs", 3), ("b.ml", 2), ("gone.sh", 1)]);
        let mut census = measured(&[("a.rs", 3)]);
        let stale = check(&census, &recorded, Some(6));
        assert_eq!(stale.len(), 2, "{stale:#?}");
        assert!(stale[0].starts_with(LEDGER) && stale[0].contains("row for b.ml"));
        assert!(stale[1].contains("row for gone.sh") && stale[1].contains("--bless` drops it"));
        census
            .unreadable
            .insert(String::from("b.ml"), String::from("b.ml:1: open"));
        let found = check(&census, &recorded, Some(6));
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].contains("row for gone.sh"));
    }

    #[test]
    fn bless_lowers_and_drops_rows_and_lowers_the_ceiling() {
        let recorded = rows(&[("a.rs", 3), ("b.ml", 2), ("gone.sh", 4)]);
        let fallen = rows(&[("b.ml", 1), ("a.rs", 3)]);
        let (ledger, ceiling) = bless(&fallen, &recorded, Some(9)).expect("only lower");
        assert_eq!(read_ledger(&ledger), (fallen.clone(), Vec::new()));
        assert_eq!(read_ceiling(&ceiling), Some(4));
        assert!(ledger.find("\"a.rs\"") < ledger.find("\"b.ml\""));
        bless(&fallen, &recorded, Some(4)).unwrap();
    }

    #[test]
    fn bless_refuses_a_rise_a_new_row_a_forbidden_row_and_a_total_above_the_ceiling() {
        let recorded = rows(&[("a.rs", 3), ("b.ml", 2)]);
        let moved = rows(&[("a.rs", 1), ("b.ml", 2), ("c.sh", 2)]);
        let new = bless(&moved, &recorded, Some(5)).expect_err("a new row");
        assert_eq!(new.len(), 1, "{new:?}");
        assert!(new[0].starts_with("c.sh: 2 line(s)") && new[0].contains("no row for it"));
        let shifted = rows(&[("a.rs", 1), ("b.ml", 4)]);
        let rose = bless(&shifted, &recorded, Some(5)).expect_err("a rise");
        assert_eq!(rose.len(), 1, "{rose:?}");
        assert!(rose[0].starts_with("b.ml: 4 line(s)") && rose[0].contains("above the 2"));
        let fallen = rows(&[("a.rs", 3)]);
        let above = bless(&fallen, &recorded, Some(2)).expect_err("above the ceiling");
        assert!(above[0].contains("above the ceiling of 2"), "{above:?}");
        bless(&fallen, &recorded, None).unwrap_err();
        let forbidden = rows(&[("proofs/A.lean", 1)]);
        let refused = bless(&forbidden, &forbidden, Some(1)).expect_err("forbidden");
        assert!(refused[0].contains("no comment debt"), "{refused:?}");
    }

    #[test]
    fn what_the_writers_write_the_readers_read_back() -> std::io::Result<()> {
        if read_ceiling(&render_ceiling(12)?) != Some(12) {
            return Err(std::io::Error::other("the ceiling failed its round trip"));
        }
        let ledger = render_ledger(&rows(&[("x.rs", 2)]))?;
        if read_ledger(&ledger).0 != rows(&[("x.rs", 2)]) || !ledger.starts_with("# SPDX-") {
            return Err(std::io::Error::other("the ledger failed its round trip"));
        }
        Ok(())
    }

    struct RejectAfter {
        bytes: usize,
    }

    impl std::fmt::Write for RejectAfter {
        fn write_str(&mut self, value: &str) -> std::fmt::Result {
            self.bytes = self.bytes.checked_sub(value.len()).ok_or(std::fmt::Error)?;
            Ok(())
        }
    }

    #[test]
    fn serialization_preserves_sorted_rows_and_ceiling_bytes() -> std::io::Result<()> {
        let measured = rows(&[("z.rs", 3), ("a.rs", 12)]);
        let ledger = render_ledger(&measured)?;
        if !ledger.ends_with("[files]\n\"a.rs\" = 12\n\"z.rs\" = 3\n")
            || !render_ceiling(15)?.ends_with("\n15\n")
        {
            return Err(std::io::Error::other("the serialized debt bytes changed"));
        }
        Ok(())
    }

    #[test]
    fn ledger_serialization_reports_every_rejected_prefix() -> std::io::Result<()> {
        let measured = rows(&[("a.rs", 12), ("z.rs", 3)]);
        let ledger = render_ledger(&measured)?;
        for bytes in 0..ledger.len() {
            let error = match render_ledger_into(&mut RejectAfter { bytes }, &measured) {
                Ok(()) => {
                    return Err(std::io::Error::other(format!(
                        "a writer accepting {bytes} bytes reported a complete ledger"
                    )));
                },
                Err(error) => error,
            };
            if error.kind() != std::io::ErrorKind::Other || !error.to_string().contains(LEDGER) {
                return Err(std::io::Error::other("the ledger failure lost its context"));
            }
        }
        render_ledger_into(
            &mut RejectAfter {
                bytes: ledger.len(),
            },
            &measured,
        )?;
        Ok(())
    }

    #[test]
    fn ceiling_serialization_reports_every_rejected_prefix() -> std::io::Result<()> {
        const TOTAL_DEBT: usize = 15;
        let ceiling = render_ceiling(TOTAL_DEBT)?;
        for bytes in 0..ceiling.len() {
            let error = match render_ceiling_into(&mut RejectAfter { bytes }, TOTAL_DEBT) {
                Ok(()) => {
                    return Err(std::io::Error::other(format!(
                        "a writer accepting {bytes} bytes reported a complete ceiling"
                    )));
                },
                Err(error) => error,
            };
            if error.kind() != std::io::ErrorKind::Other || !error.to_string().contains(CEILING) {
                return Err(std::io::Error::other(
                    "the ceiling failure lost its context",
                ));
            }
        }
        render_ceiling_into(
            &mut RejectAfter {
                bytes: ceiling.len(),
            },
            TOTAL_DEBT,
        )?;
        Ok(())
    }

    #[test]
    fn a_ledger_line_that_is_not_a_row_is_a_finding() {
        let (found, problems) = read_ledger(
            "# a\n\"early.rs\" = 1\n[files]\n\"a.rs\" = 2\n\"a.rs\" = 3\nb.rs = 4\n\"c.rs\" = many\n[files]\n",
        );
        assert_eq!(found, rows(&[("a.rs", 3)]));
        assert_eq!(problems.len(), 5, "{problems:#?}");
        assert!(problems[0].contains(":2:"));
        assert!(problems[1].contains("a second row for a.rs"));
    }

    #[test]
    fn a_census_counts_each_language_and_names_what_it_cannot_read() {
        let mut census = Census::default();
        census
            .record("a.sh", Language::Shell, "# a\necho b # c\n")
            .expect("the fixture counts fit");
        census
            .record("b.ml", Language::OCaml, "let x = 1\n(* open")
            .expect("the fixture counts fit");
        census
            .record("c.rs", Language::Rust, "fn f() {}\n")
            .expect("the fixture counts fit");
        assert_eq!(census.debt, rows(&[("a.sh", 2)]));
        assert_eq!(census.total(), 2);
        assert!(census.headless.contains("a.sh") && census.headless.contains("c.rs"));
        assert_eq!(census.unreadable.len(), 1);
        assert!(census.unreadable["b.ml"].starts_with("b.ml:2: an unterminated comment"));
        let summary = census.summary();
        assert!(
            summary.starts_with("rust 0 line(s) across 1 file(s) read, ocaml 0"),
            "{summary}"
        );
        assert!(
            summary.ends_with("shell 2 line(s) across 1 file(s) read"),
            "{summary}"
        );
    }

    #[test]
    fn bless_writes_both_files_and_nothing_while_it_refuses() {
        let scratch = Scratch::new("comments-bless", &[]).expect("a scratch directory");
        let mut census = Census::default();
        census
            .record("a.sh", Language::Shell, "# a\n")
            .expect("the fixture counts fit");
        let new = blessed(scratch.path(), &census, &rows(&[]), Some(9)).expect("runs");
        assert!(new[0].contains("no row for it"), "{new:?}");
        let rose = blessed(scratch.path(), &census, &rows(&[("a.sh", 0)]), Some(9)).expect("runs");
        assert!(rose[0].contains("above the 0"), "{rose:?}");
        std::fs::metadata(scratch.path().join(LEDGER)).unwrap_err();
        let recorded = rows(&[("a.sh", 3), ("gone.sh", 1)]);
        let written = blessed(scratch.path(), &census, &recorded, Some(4)).expect("runs");
        assert!(written.is_empty(), "{written:?}");
        let ledger = std::fs::read_to_string(scratch.path().join(LEDGER)).expect("the ledger");
        assert_eq!(read_ledger(&ledger).0, rows(&[("a.sh", 1)]));
        let ceiling = std::fs::read_to_string(scratch.path().join(CEILING)).expect("the ceiling");
        assert_eq!(read_ceiling(&ceiling), Some(1));
        census
            .record("b.ml", Language::OCaml, "(* open")
            .expect("the fixture counts fit");
        let unreadable = blessed(scratch.path(), &census, &recorded, Some(9)).expect("runs");
        assert!(
            unreadable
                .last()
                .is_some_and(|last| last.contains("writes nothing"))
        );
    }

    #[test]
    fn a_ceiling_is_one_count_and_nothing_else() {
        assert_eq!(read_ceiling("# a\n\n 7 \n"), Some(7));
        assert_eq!(read_ceiling("# a\n"), None);
        assert_eq!(read_ceiling("7\n8\n"), None);
        assert_eq!(read_ceiling("seven\n"), None);
    }
}
