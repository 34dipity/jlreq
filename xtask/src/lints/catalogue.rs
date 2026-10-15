// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The catalogue document and the fixtures, held to the kinds the code declares.
//!
//! `docs/design/strictness.md` gives every family a section titled as `kinds.rs` titles it, and every kind one row of its family's table: its label, what it refuses, its remedy and its status.
//! The labels are held to [`Kind::ALL`] in both directions, each row to its family's section, the remedy to [`Kind::remedy`] word for word, and the status to what the family's file enforces.
//! What a kind refuses is the document's own prose, and only held to being written.
//!
//! Every enforced kind has a directory under `xtask/tests/lints/` named by its label, holding `refused.rs.in` and `accepted.rs.in`, and a pending kind has none.
//! Every family runs over each fixture.
//! The refused one must yield that kind and nothing else, on exactly the lines it marks with a trailing `//~ <kind>`, and the accepted one, which marks nothing, must yield nothing at all.
//! A fixture is read as the file `crates/fixture/src/lib.rs`, a library source of no real crate, unless a line `//@ path: <path>` names the file it stands for, because a rule may decide by where a file is.
//! [`fixture_path`] is the one reader of that line, so every check that runs a fixture reads it as the same file.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use super::universe::FIXTURES;
use super::{Family, Kind, Status, scan_source};
use crate::process;

/// The catalogue document, as a repository path.
const DOCUMENT: &str = "docs/design/strictness.md";

/// The header of the table a family's section lists its kinds in.
const COLUMNS: [&str; 4] = ["Kind", "Refuses", "Remedy", "Status"];

/// The two fixtures of an enforced kind.
const FIXTURE_FILES: [&str; 2] = ["refused.rs.in", "accepted.rs.in"];

/// The file a fixture is read as unless it says otherwise.
const FIXTURE_PATH: &str = "crates/fixture/src/lib.rs";

/// What a fixture's line naming the file it stands for begins with.
const PATH_LINE: &str = "//@ path:";

/// What the catalogue document and the fixtures of the repository at `root` say that the code does not.
///
/// # Errors
///
/// Git could not list the fixtures, or one could not be read.
pub(super) fn violations(root: &Path) -> io::Result<Vec<String>> {
    let mut violations = match fs::read_to_string(root.join(DOCUMENT)) {
        Ok(text) => document_violations(&text),
        Err(error) => vec![format!("{DOCUMENT}: cannot be read: {error}")],
    };
    violations.extend(fixture_violations(root)?);
    Ok(violations)
}

/// Every way the catalogue document `text` disagrees with the kinds the code declares.
#[must_use]
pub fn document_violations(text: &str) -> Vec<String> {
    let mut violations = Vec::new();
    let mut section: Option<Family> = None;
    let mut in_table = false;
    let mut listed: BTreeSet<Kind> = BTreeSet::new();
    for (index, line) in text.lines().enumerate() {
        let number = index.saturating_add(1);
        if let Some(heading) = line.strip_prefix("## ") {
            section = Family::ALL
                .iter()
                .copied()
                .find(|family| family.title() == heading.trim());
            in_table = false;
            continue;
        }
        let Some(cells) = cells(line) else {
            in_table = false;
            continue;
        };
        if cells == COLUMNS {
            in_table = true;
            continue;
        }
        if !in_table
            || cells
                .iter()
                .all(|cell| cell.chars().all(|c| c == '-' || c == ':'))
        {
            continue;
        }
        let at = format!("{DOCUMENT}:{number}");
        let [label, refuses, remedy, status] = cells.as_slice() else {
            violations.push(format!(
                "{at}: a row of four cells, and this has {}",
                cells.len()
            ));
            continue;
        };
        let named = label
            .strip_prefix('`')
            .and_then(|rest| rest.strip_suffix('`'))
            .and_then(Kind::from_label);
        let Some(kind) = named else {
            violations.push(format!(
                "{at}: {label} is not a kind `xtask/src/lints/kinds.rs` declares"
            ));
            continue;
        };
        if !listed.insert(kind) {
            violations.push(format!("{at}: `{kind}` is listed a second time"));
        }
        violations.extend(row_violations(
            &at,
            kind,
            section,
            CatalogueRow {
                refuses,
                remedy,
                status,
            },
        ));
    }
    violations.extend(
        Kind::ALL
            .iter()
            .filter(|kind| !listed.contains(*kind))
            .map(|kind| {
                format!(
                    "{DOCUMENT}: `{kind}` has no row; list it under `## {title}`",
                    title = kind.family().title()
                )
            }),
    );
    violations
}

/// The cells of a table row, trimmed, or `None` when the line is not one.
fn cells(line: &str) -> Option<Vec<&str>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    Some(inner.split('|').map(str::trim).collect())
}

/// Every way one row of the catalogue disagrees with the code about `kind`.
#[derive(Clone, Copy)]
struct CatalogueRow<'a> {
    refuses: &'a str,
    remedy: &'a str,
    status: &'a str,
}

fn row_violations(
    at: &str,
    kind: Kind,
    section: Option<Family>,
    row: CatalogueRow<'_>,
) -> Vec<String> {
    let CatalogueRow {
        refuses,
        remedy,
        status,
    } = row;
    let mut violations = Vec::new();
    let family = kind.family();
    if section != Some(family) {
        violations.push(format!(
            "{at}: `{kind}` is listed outside `## {title}`, the section of {file}, which finds it",
            title = family.title(),
            file = family.file()
        ));
    }
    if refuses.is_empty() {
        violations.push(format!("{at}: `{kind}` does not say what it refuses"));
    }
    if remedy != kind.remedy() {
        violations.push(format!(
            "{at}: `{kind}`'s remedy is not the one `Kind::remedy` gives; copy it from \
             `xtask/src/lints/kinds.rs`"
        ));
    }
    let actual = kind.status();
    if status != actual.label() {
        violations.push(format!(
            "{at}: `{kind}` is written as `{status}`, and {file} makes it `{actual}`",
            file = family.file(),
            actual = actual.label()
        ));
    }
    violations
}

/// Every way the fixtures under `xtask/tests/lints/` of the repository at `root` disagree with the kinds and their rules.
///
/// # Errors
///
/// Git could not list the fixtures, or one could not be read.
pub fn fixture_violations(root: &Path) -> io::Result<Vec<String>> {
    let mut violations = Vec::new();
    let mut present: BTreeMap<Kind, BTreeSet<&str>> = BTreeMap::new();
    let listed = process::tracked_paths(root, &[FIXTURES.trim_end_matches('/')])?;
    for path in &listed {
        let rest = path.strip_prefix(FIXTURES).unwrap_or(path);
        let placed = rest
            .split_once('/')
            .filter(|(_, file)| FIXTURE_FILES.contains(file));
        let Some((label, file)) = placed else {
            violations.push(format!(
                "{path}: a fixture is `{FIXTURES}<kind>/refused.rs.in` or \
                 `{FIXTURES}<kind>/accepted.rs.in`, and nothing else is kept there"
            ));
            continue;
        };
        match Kind::from_label(label) {
            Some(kind) if kind.status() == Status::Enforced => {
                present.entry(kind).or_default().insert(file);
            },
            Some(kind) => violations.push(format!(
                "{path}: `{kind}` is pending; its fixtures arrive with the rule that enforces it"
            )),
            None => violations.push(format!("{path}: `{label}` is not a kind")),
        }
    }
    for kind in Kind::ALL
        .iter()
        .filter(|kind| kind.status() == Status::Enforced)
    {
        for file in FIXTURE_FILES {
            let path = format!("{FIXTURES}{kind}/{file}");
            if !present.get(kind).is_some_and(|files| files.contains(file)) {
                violations.push(format!(
                    "{path}: `{kind}` is enforced and has no such fixture"
                ));
                continue;
            }
            let text = fs::read_to_string(root.join(&path))?;
            let refused = file == "refused.rs.in";
            violations.extend(fixture(
                root,
                *kind,
                &path,
                Fixture {
                    text: &text,
                    refused,
                },
            )?);
        }
    }
    Ok(violations)
}

/// The repository path the fixture `text` stands for: the one a line `//@ path: <path>` names, or `crates/fixture/src/lib.rs` when no line does.
#[must_use]
pub fn fixture_path(text: &str) -> &str {
    text.lines()
        .find_map(|line| line.trim().strip_prefix(PATH_LINE))
        .map_or(FIXTURE_PATH, str::trim)
}

/// Every way the fixture `text` at `path` fails to show `kind`: refused on its marked lines if `refused`, and not at all otherwise.
#[derive(Clone, Copy)]
struct Fixture<'a> {
    text: &'a str,
    refused: bool,
}

fn fixture(root: &Path, kind: Kind, path: &str, contents: Fixture<'_>) -> io::Result<Vec<String>> {
    let Fixture { text, refused } = contents;
    let mut violations = Vec::new();
    let mut marked = BTreeSet::new();
    let mut named = 0_usize;
    for (index, line) in text.lines().enumerate() {
        let number = index.saturating_add(1);
        if line.trim().starts_with(PATH_LINE) {
            named = named.saturating_add(1);
            if named > 1 {
                violations.push(format!(
                    "{path}:{number}: a second `{PATH_LINE}` line; a fixture stands for one file"
                ));
            }
        }
        let Some((_, label)) = line.split_once("//~") else {
            continue;
        };
        marked.insert(number);
        if label.trim() != kind.label() {
            violations.push(format!(
                "{path}:{number}: marks `{label}`, and this is `{kind}`'s fixture",
                label = label.trim()
            ));
        }
    }
    let scanned = match scan_source(root, fixture_path(text), text) {
        Ok(scanned) => scanned,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            violations.push(format!("{path}: does not parse: {error}"));
            return Ok(violations);
        },
        Err(error) => return Err(error),
    };
    violations.extend(scanned.refusals);
    let mut found = BTreeSet::new();
    for finding in &scanned.findings {
        let line = finding.line;
        if !refused {
            violations.push(format!(
                "{path}:{line}: yields `{found}`: {message}; an accepted fixture yields nothing",
                found = finding.kind,
                message = finding.message
            ));
        } else if finding.kind == kind {
            found.insert(line);
        } else {
            violations.push(format!(
                "{path}:{line}: yields `{other}` as well; a refused fixture shows its own kind \
                 and no other",
                other = finding.kind
            ));
        }
    }
    if refused && marked.is_empty() {
        violations.push(format!("{path}: marks no line with `//~ {kind}`"));
    }
    if !refused && !marked.is_empty() {
        violations.push(format!("{path}: an accepted fixture marks no line"));
    }
    if refused {
        violations.extend(
            marked
                .difference(&found)
                .map(|line| format!("{path}:{line}: is marked and yields no `{kind}`")),
        );
        violations.extend(
            found.difference(&marked).map(|line| {
                format!("{path}:{line}: yields `{kind}` and is not marked `//~ {kind}`")
            }),
        );
    }
    Ok(violations)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{COLUMNS, document_violations, fixture, fixture_path};
    use crate::lints::{Family, Kind};

    /// The catalogue document the code describes, with every row correct.
    fn catalogue() -> String {
        let mut lines = vec![String::from(
            "# Strictness\n\nIntroduction.\n\n| A | B |\n|---|---|\n| `nothing` | here |",
        )];
        for family in Family::ALL {
            lines.push(format!("\n## {}\n\nProse.\n", family.title()));
            lines.push(format!("| {} |\n|---|---|---|---|", COLUMNS.join(" | ")));
            lines.extend(family.kinds().map(|kind| {
                format!(
                    "| `{kind}` | Something. | {remedy} | {status} |",
                    remedy = kind.remedy(),
                    status = kind.status().label()
                )
            }));
        }
        lines.join("\n")
    }

    #[test]
    fn a_document_stating_every_kind_as_the_code_does_holds() {
        let violations = document_violations(&catalogue());
        assert!(violations.is_empty(), "{violations:#?}");
    }

    #[test]
    fn a_missing_row_a_stray_row_and_a_row_written_twice_are_refused() {
        let text = catalogue()
            .replace("| `unit-error` |", "| `unit-errors` |")
            .replace(
                "| `string-error` |",
                &format!(
                    "| `glob-import` | Twice. | {} | enforced |\n| `string-error` |",
                    Kind::GlobImport.remedy()
                ),
            );
        let violations = document_violations(&text);
        assert_eq!(violations.len(), 4, "{violations:#?}");
        assert!(
            violations[0].contains("`glob-import` is listed outside `## Defaults and imports`")
        );
        assert!(violations[1].contains("`unit-errors` is not a kind"));
        assert!(violations[2].contains("`glob-import` is listed a second time"));
        assert!(violations[3].contains(
            "`unit-error` has no row; list it under `## Results, computations and the runtime`"
        ));
    }

    #[test]
    fn a_wrong_status_a_changed_remedy_and_an_empty_description_are_refused() {
        let allow = Kind::AllowAttribute;
        let text = catalogue().replace(
            &format!("| `{allow}` | Something. | {} | enforced |", allow.remedy()),
            "| `allow-attribute` |  | Reworded. | pending |",
        );
        let violations = document_violations(&text);
        assert_eq!(violations.len(), 3, "{violations:#?}");
        assert!(violations[0].contains("does not say what it refuses"));
        assert!(violations[1].contains("remedy is not the one `Kind::remedy` gives"));
        assert!(violations[2].contains("is written as `pending`"));
        let short = catalogue().replace("| Something. |", "|");
        assert!(document_violations(&short)[0].contains("a row of four cells, and this has 3"));
    }

    #[test]
    fn a_row_outside_every_family_section_is_refused() {
        let text = catalogue().replace("## Attributes and redirects", "## Something else");
        let violations = document_violations(&text);
        let outside = violations
            .iter()
            .filter(|violation| {
                violation.contains("is listed outside `## Attributes and redirects`")
            })
            .count();
        assert_eq!(
            outside,
            Family::Attributes.kinds().count(),
            "{violations:#?}"
        );
    }

    fn check(kind: Kind, text: &str, refused: bool) -> Vec<String> {
        fixture(
            Path::new("."),
            kind,
            "f.rs.in",
            super::Fixture { text, refused },
        )
        .expect("the fixture is read")
    }

    #[test]
    fn a_refused_fixture_yields_its_kind_on_exactly_the_lines_it_marks() {
        let good = "#![allow(dead_code)] //~ allow-attribute\nfn f() {}\n";
        assert!(check(Kind::AllowAttribute, good, true).is_empty());

        {
            let unmarked = "#![allow(dead_code)]\n#[allow(x)] //~ allow-attribute\nfn f() {}\n";
            let violations = check(Kind::AllowAttribute, unmarked, true);
            assert_eq!(
                violations,
                ["f.rs.in:1: yields `allow-attribute` and is not marked `//~ allow-attribute`"]
            );
        }

        {
            let wrong = "fn f() {} //~ allow-attribute\nuse a::*; //~ glob\n";
            let violations = check(Kind::AllowAttribute, wrong, true);
            assert_eq!(violations.len(), 4, "{violations:#?}");
            assert!(violations[0].contains(":2: marks `glob`"));
            assert!(violations[1].contains(":2: yields `glob-import` as well"));
            assert!(violations[2].contains(":1: is marked and yields no `allow-attribute`"));
            assert!(violations[3].contains(":2: is marked and yields no `allow-attribute`"));
        }

        let nothing = check(Kind::GlobImport, "fn f() {}\n", true);
        assert_eq!(nothing, ["f.rs.in: marks no line with `//~ glob-import`"]);
    }

    #[test]
    fn an_accepted_fixture_marks_nothing_and_yields_nothing() {
        assert!(check(Kind::GlobImport, "use a::prelude::*;\n", false).is_empty());
        let violations = check(Kind::GlobImport, "use a::*; //~ glob-import\n", false);
        assert_eq!(violations.len(), 2, "{violations:#?}");
        assert!(
            violations[0].contains(
                ":1: yields `glob-import`: `use a::*`; an accepted fixture yields nothing"
            )
        );
        assert!(violations[1].contains("an accepted fixture marks no line"));
        let broken = check(Kind::GlobImport, "fn (\n", false);
        assert!(
            broken[0].starts_with("f.rs.in: does not parse"),
            "{broken:?}"
        );
    }

    #[test]
    fn a_fixture_can_name_the_file_it_stands_for_once() {
        let text = "//@ path: crates/jlreq-core/src/x.rs\nuse a::*; //~ glob-import\n";
        assert_eq!(fixture_path(text), "crates/jlreq-core/src/x.rs");
        assert!(check(Kind::GlobImport, text, true).is_empty());
        assert_eq!(fixture_path("use a::*;\n"), "crates/fixture/src/lib.rs");

        let twice = format!("{text}//@ path: xtask/src/y.rs\n");
        assert_eq!(fixture_path(&twice), "crates/jlreq-core/src/x.rs");
        assert_eq!(
            check(Kind::GlobImport, &twice, true),
            ["f.rs.in:3: a second `//@ path:` line; a fixture stands for one file"]
        );
    }
}
