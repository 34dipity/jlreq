// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The debt the `lints` gate holds: how many findings of each enforced kind each file still carries, and the ceiling on their total.
//!
//! The ledger, `docs/strictness/lints.toml`, has one table per enforced kind and one row per file that still carries it.
//! A table with no rows is a kind with no debt, and every finding of it is refused.
//! Its total is also written in `xtask/ceilings/lints.txt`, so that debt growing is a number changing in a file of its own.
//!
//! Three things write them, and each can only do what it is for.
//! `--bless` writes only decreases: it lowers every row the tree has fallen below and removes every row the tree has emptied, and it refuses when any file would hold more findings of a kind than its row does, a file with no row included, so a fix elsewhere never pays for a new finding.
//! `--introduce <kind>` writes the table of a kind that has just become enforced, and nothing else: it is accepted once per kind, while the ledger has no table for it, so the change that enforces a kind records the debt it found and cannot record any other.
//! And a person, who moves a row by hand when a file is renamed or code carrying debt moves to another file, in the change a reviewer reads, and whose edit the gate reads like anyone else's.
//!
//! The comment lines above the first table and above the ceiling's number are kept as they are when either is written, so what the files say about themselves is written in the files.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::{Finding, Kind};

/// Invalid lint ledger state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LedgerError(String);

#[cfg(test)]
impl LedgerError {
    /// Whether the message contains `text`.
    fn contains(&self, text: &str) -> bool {
        self.0.contains(text)
    }
}

impl From<String> for LedgerError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl fmt::Display for LedgerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for LedgerError {}

/// The ledger, as a repository path.
pub(super) const LEDGER: &str = "docs/strictness/lints.toml";

/// The ceiling on the ledger's total, as a repository path.
pub(super) const CEILING: &str = "xtask/ceilings/lints.txt";

/// A count per file, per kind.
pub(super) type Counts = BTreeMap<Kind, BTreeMap<String, usize>>;

/// Count `findings` per kind and file.
pub(super) fn count(findings: &[Finding]) -> Counts {
    let mut counts = Counts::new();
    let keys = findings
        .iter()
        .map(|finding| (finding.kind, finding.file.as_str()));
    for ((kind, file), count) in crate::shared::frequencies(keys) {
        counts
            .entry(kind)
            .or_default()
            .insert(file.to_owned(), count);
    }
    counts
}

/// A ledger accepts only rows whose combined count fits the host.
fn checked_total(tables: &Counts) -> Option<usize> {
    crate::shared::checked_total(tables.values().flat_map(BTreeMap::values).copied())
}

/// The ledger file: the comment lines it opens with, and a table for every kind it holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Ledger {
    /// Every line before the first table, each blank or a comment.
    preamble: Vec<String>,
    /// Every kind with a table, and the rows of that table.
    tables: Counts,
}

impl Ledger {
    /// Read a ledger, refusing every line it cannot read rather than passing over it.
    ///
    /// # Errors
    ///
    /// One message per line that is not a comment, a known kind's table header, or a row `"path" = count` with a positive count, and per table or row written twice.
    pub(super) fn parse(text: &str) -> Result<Self, Vec<String>> {
        let mut ledger = Self::default();
        let mut errors = Vec::new();
        let mut table: Option<Kind> = None;
        for (number, raw) in (1_usize..).zip(text.lines()) {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                if table.is_none() {
                    ledger.preamble.push(raw.to_owned());
                }
                continue;
            }
            if let Some(label) = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
            {
                match Kind::from_label(label) {
                    Some(kind) if !ledger.tables.contains_key(&kind) => {
                        ledger.tables.insert(kind, BTreeMap::new());
                        table = Some(kind);
                    },
                    Some(kind) => {
                        errors.push(format!("{LEDGER}:{number}: `{kind}` has a second table"));
                        table = None;
                    },
                    None => {
                        errors.push(format!(
                            "{LEDGER}:{number}: `[{label}]` names no kind docs/design/strictness.md lists"
                        ));
                        table = None;
                    },
                }
                continue;
            }
            match (table, row(line)) {
                (Some(kind), Some((file, count))) => {
                    let rows = ledger.tables.entry(kind).or_default();
                    if rows.insert(file.to_owned(), count).is_some() {
                        errors.push(format!(
                            "{LEDGER}:{number}: `{kind}` has a second row for {file}"
                        ));
                    }
                },
                (None, Some(_)) => errors.push(format!(
                    "{LEDGER}:{number}: a row outside any kind's table: {line}"
                )),
                (_, None) => errors.push(format!(
                    "{LEDGER}:{number}: is neither a comment, a kind's table header, nor a row \
                     `\"path\" = count` with a count above zero: {line}"
                )),
            }
        }
        if checked_total(&ledger.tables).is_none() {
            errors.push(format!(
                "{LEDGER}: the finding count exceeds the host range"
            ));
        }
        if errors.is_empty() {
            Ok(ledger)
        } else {
            Err(errors)
        }
    }

    /// Whether `kind` has a table, empty or not.
    pub(super) fn holds(&self, kind: Kind) -> bool {
        self.tables.contains_key(&kind)
    }

    /// The sum of every row.
    pub(super) fn total(&self) -> usize {
        self.tables.values().flat_map(BTreeMap::values).sum()
    }

    /// The count `kind` holds for `file`, zero when there is no row.
    fn holding(&self, kind: Kind, file: &str) -> usize {
        self.tables
            .get(&kind)
            .and_then(|rows| rows.get(file))
            .copied()
            .unwrap_or(0)
    }

    /// The ledger file this ledger is: its preamble, then each table in catalogue order with its rows in path order.
    pub(super) fn render(&self) -> String {
        let mut lines = self.preamble.clone();
        for (kind, rows) in &self.tables {
            if lines.last().is_some_and(|last| !last.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{kind}]"));
            lines.extend(
                rows.iter()
                    .map(|(file, count)| format!("\"{file}\" = {count}")),
            );
        }
        joined(&lines)
    }
}

/// Lines, each ended by a newline.
fn joined(lines: &[String]) -> String {
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// A row `"path" = count` with a count above zero.
fn row(line: &str) -> Option<(&str, usize)> {
    let (name, count) = line.rsplit_once('=')?;
    let file = name.trim().strip_prefix('"')?.strip_suffix('"')?;
    let count: usize = match count.trim().parse() {
        Ok(count) => count,
        Err(_) => return None,
    };
    let plain = !file.is_empty() && !file.contains(['"', '\\']);
    (plain && count > 0).then_some((file, count))
}

/// The ceiling file: its comment lines and the one number it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Ceiling {
    /// Every line, with the number's line held as `None`.
    lines: Vec<Option<String>>,
    /// The number.
    pub(super) value: usize,
}

impl Ceiling {
    /// Read the ceiling: comment and blank lines, and exactly one line holding a number.
    ///
    /// # Errors
    ///
    /// The file holds no number, more than one, or a line that is neither a comment nor a number.
    pub(super) fn parse(text: &str) -> Result<Self, LedgerError> {
        let mut lines = Vec::new();
        let mut value = None;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                lines.push(Some(raw.to_owned()));
                continue;
            }
            match (value, line.parse::<usize>()) {
                (None, Ok(number)) => {
                    value = Some(number);
                    lines.push(None);
                },
                _ => {
                    return Err(format!(
                        "{CEILING}: holds comment lines and one number, and `{line}` is not that"
                    )
                    .into());
                },
            }
        }
        let value = value.ok_or_else(|| format!("{CEILING}: holds no number"))?;
        Ok(Self { lines, value })
    }

    /// The ceiling file holding `value` in place of its number.
    pub(super) fn render(&self, value: usize) -> String {
        let lines: Vec<String> = self
            .lines
            .iter()
            .map(|line| line.clone().unwrap_or_else(|| value.to_string()))
            .collect();
        joined(&lines)
    }
}

/// Everything the ledger and the ceiling say about what the tree holds today.
///
/// `enforced` is every kind whose rule runs; `findings` are those rules' findings, and `measured` their counts.
#[derive(Clone, Copy)]
pub(super) struct Standing<'a> {
    pub(super) ledger: &'a Ledger,
    pub(super) ceiling: &'a Ceiling,
    pub(super) enforced: &'a BTreeSet<Kind>,
}

pub(super) fn compare(
    measured: &Counts,
    findings: &[Finding],
    standing: Standing<'_>,
) -> Vec<String> {
    let Standing {
        ledger,
        ceiling,
        enforced,
    } = standing;
    let mut violations = Vec::new();
    for kind in Kind::ALL {
        match (enforced.contains(kind), ledger.holds(*kind)) {
            (true, false) => violations.push(format!(
                "{LEDGER}: `{kind}` is enforced and has no table; run `cargo run -p xtask -- lints \
                 --introduce {kind}`, which records the debt the tree holds today and nothing else"
            )),
            (false, true) => violations.push(format!(
                "{LEDGER}: holds a table for `{kind}`, whose rule does not run; a kind is \
                 introduced by the change that enforces it"
            )),
            _ => {},
        }
    }
    for (kind, files) in measured {
        if !ledger.holds(*kind) {
            continue;
        }
        let debt = ledger
            .tables
            .get(kind)
            .map_or(0, |rows| rows.values().sum::<usize>());
        for (file, count) in files {
            let held = ledger.holding(*kind, file);
            if *count <= held {
                continue;
            }
            violations.extend(
                findings
                    .iter()
                    .filter(|finding| finding.kind == *kind && finding.file == *file)
                    .map(ToString::to_string),
            );
            let description = if debt == 0 {
                format!("`{kind}` holds no debt anywhere, so every finding of it is refused")
            } else {
                format!("{LEDGER} holds {held}")
            };
            violations.push(format!(
                "{file}: {count} `{kind}` finding(s), and {description}. {remedy}",
                remedy = kind.remedy()
            ));
        }
    }
    for (kind, rows) in &ledger.tables {
        for (file, held) in rows {
            let count = measured
                .get(kind)
                .and_then(|files| files.get(file))
                .copied()
                .unwrap_or(0);
            if count < *held {
                violations.push(format!(
                    "{LEDGER}: holds {held} `{kind}` finding(s) for {file}, which has {count}; run \
                     `cargo run -p xtask -- lints --bless` to lower it, so that the room a fix made \
                     cannot be spent on a new finding"
                ));
            }
        }
    }
    let total = ledger.total();
    if ceiling.value != total {
        violations.push(format!(
            "{CEILING}: holds {ceiling}, and {LEDGER} totals {total}; the two move together, and \
             `--bless` and `--introduce` write both",
            ceiling = ceiling.value
        ));
    }
    violations
}

/// The ledger holding what the tree holds today, when that only lowers or removes rows.
///
/// # Errors
///
/// A kind is enforced and has no table, has a table and is not enforced, or has a file that would hold more findings than its row does, a file with no row included.
pub(super) fn bless(
    measured: &Counts,
    ledger: &Ledger,
    ceiling: &Ceiling,
    enforced: &BTreeSet<Kind>,
) -> Result<Ledger, Vec<String>> {
    let mut refusals = Vec::new();
    let mut blessed = Ledger {
        preamble: ledger.preamble.clone(),
        tables: Counts::new(),
    };
    for kind in Kind::ALL {
        let now = measured.get(kind).cloned().unwrap_or_default();
        match (enforced.contains(kind), ledger.tables.get(kind)) {
            (true, None) => refusals.push(format!(
                "`{kind}` is enforced and {LEDGER} has no table for it; `--introduce {kind}` \
                 records its debt, and `--bless` only lowers debt already recorded"
            )),
            (false, Some(_)) => refusals.push(format!(
                "{LEDGER} holds a table for `{kind}`, whose rule does not run"
            )),
            (false, None) => {},
            (true, Some(rows)) => {
                for (file, count) in &now {
                    let held = rows.get(file).copied().unwrap_or(0);
                    if *count > held {
                        refusals.push(format!(
                            "{file} would hold {count} `{kind}` finding(s), and {LEDGER} holds \
                             {held}; `--bless` only lowers and removes rows, so fix the new \
                             finding(s): {remedy} If they came with code moved from another \
                             file, move that file's row to {file} by hand, in the change a \
                             reviewer reads",
                            remedy = kind.remedy()
                        ));
                    }
                }
                blessed.tables.insert(*kind, now);
            },
        }
    }
    let Some(total) = checked_total(&blessed.tables) else {
        refusals.push(format!(
            "{LEDGER}: the finding count exceeds the host range"
        ));
        return Err(refusals);
    };
    if total > ceiling.value {
        refusals.push(format!(
            "the ledger would total {total}, and {CEILING} holds {ceiling}; `--bless` never raises \
             the ceiling",
            ceiling = ceiling.value
        ));
    }
    if refusals.is_empty() {
        Ok(blessed)
    } else {
        Err(refusals)
    }
}

/// The ledger with a table for `kind`, which has just become enforced, holding what the tree holds of it today.
///
/// # Errors
///
/// `kind` is not enforced, already has a table, or the ceiling does not equal the ledger's total, so that adding to it would add to a number nobody can account for.
pub(super) fn introduce(
    kind: Kind,
    measured: &Counts,
    standing: Standing<'_>,
) -> Result<Ledger, LedgerError> {
    let Standing {
        ledger,
        ceiling,
        enforced,
    } = standing;
    if !enforced.contains(&kind) {
        return Err(format!(
            "`{kind}` is pending; list it in `ENFORCED` in {family} with the rule that finds it, \
             then introduce it",
            family = kind.family().file()
        )
        .into());
    }
    if ledger.holds(kind) {
        return Err(format!(
            "{LEDGER} already has a table for `{kind}`; a kind is introduced once, by the change \
             that enforces it, and from then on its debt only falls"
        )
        .into());
    }
    let total = ledger.total();
    if ceiling.value != total {
        return Err(format!(
            "{CEILING} holds {ceiling}, and {LEDGER} totals {total}; settle the two before \
             introducing a kind",
            ceiling = ceiling.value
        )
        .into());
    }
    let mut introduced = ledger.clone();
    introduced
        .tables
        .insert(kind, measured.get(&kind).cloned().unwrap_or_default());
    if checked_total(&introduced.tables).is_none() {
        return Err(format!("{LEDGER}: the finding count exceeds the host range").into());
    }
    Ok(introduced)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{Ceiling, Counts, Ledger, Standing, bless, compare, count, introduce};
    use crate::lints::{Finding, Kind};

    const PREAMBLE: &str = "# The debt.\n#\n# Second line.\n\n";

    fn finding(kind: Kind, file: &str, line: usize) -> Finding {
        Finding {
            file: file.to_owned(),
            line,
            kind,
            message: format!("at {line}"),
        }
    }

    fn enforced(kinds: &[Kind]) -> BTreeSet<Kind> {
        kinds.iter().copied().collect()
    }

    fn counts(rows: &[(Kind, &str, usize)]) -> Counts {
        let mut counts = Counts::new();
        for (kind, file, count) in rows {
            counts
                .entry(*kind)
                .or_default()
                .insert((*file).to_owned(), *count);
        }
        counts
    }

    fn ceiling(value: usize) -> Ceiling {
        Ceiling::parse(&format!("# The ceiling.\n{value}\n")).expect("a ceiling")
    }

    #[test]
    fn ledger_rejects_an_unrepresentable_total() {
        let text = format!(
            r#"[allow-attribute]
"a.rs" = {}
[glob-import]
"b.rs" = 1
"#,
            usize::MAX
        );
        let errors = Ledger::parse(&text).expect_err("the two counts overflow");
        assert!(
            errors
                .iter()
                .any(|error| error.contains("exceeds the host range"))
        );
        let boundary = format!(
            r#"[allow-attribute]
"a.rs" = {}
"#,
            usize::MAX
        );
        assert_eq!(
            Ledger::parse(&boundary).expect("the maximum fits").total(),
            usize::MAX
        );
    }

    #[test]
    fn a_ledger_is_read_and_written_back_byte_for_byte() {
        let text = format!(
            "{PREAMBLE}[allow-attribute]\n\"a.rs\" = 1\n\n[glob-import]\n\"a.rs\" = 2\n\"b/c.rs\" = 3\n"
        );
        let ledger = Ledger::parse(&text).expect("the ledger reads");
        assert_eq!(ledger.total(), 6);
        assert!(ledger.holds(Kind::GlobImport));
        assert!(!ledger.holds(Kind::UnitError));
        assert_eq!(ledger.render(), text);
    }

    #[test]
    fn an_empty_table_is_kept_and_written_in_catalogue_order() {
        let ledger = Ledger::parse("[glob-import]\n[allow-attribute]\n").expect("the ledger reads");
        assert!(ledger.holds(Kind::AllowAttribute));
        assert_eq!(ledger.total(), 0);
        assert_eq!(ledger.render(), "[allow-attribute]\n\n[glob-import]\n");
    }

    #[test]
    fn every_line_the_reader_does_not_understand_is_refused() {
        let text = "[no-such-kind]\n[glob-import]\n\"a.rs\" = 0\n\"b.rs\" = two\nb.rs = 1\n\"c.rs\" = 1\n\"c.rs\" = 2\n[glob-import]\n\"d.rs\" = 1\n";
        let errors = Ledger::parse(text).expect_err("the ledger is refused");
        assert_eq!(errors.len(), 7, "{errors:#?}");
        assert!(errors[0].contains(":1: `[no-such-kind]` names no kind"));
        assert!(errors[1].contains(":3: is neither"));
        assert!(errors[4].contains(":7: `glob-import` has a second row for c.rs"));
        assert!(errors[5].contains(":8: `glob-import` has a second table"));
        assert!(errors[6].contains(":9: a row outside any kind's table"));
    }

    #[test]
    fn a_ceiling_is_one_number_among_comments() {
        let text = "# SPDX\n\n# The total.\n12\n";
        let parsed = Ceiling::parse(text).expect("the ceiling reads");
        assert_eq!(parsed.value, 12);
        assert_eq!(parsed.render(12), text);
        assert_eq!(parsed.render(9), "# SPDX\n\n# The total.\n9\n");
        Ceiling::parse("# nothing\n").unwrap_err();
        Ceiling::parse("1\n2\n").unwrap_err();
        Ceiling::parse("twelve\n").unwrap_err();
    }

    #[test]
    fn findings_are_counted_per_kind_and_file() {
        let found = [
            finding(Kind::GlobImport, "a.rs", 1),
            finding(Kind::GlobImport, "a.rs", 9),
            finding(Kind::AllowAttribute, "a.rs", 2),
        ];
        assert_eq!(
            count(&found),
            counts(&[
                (Kind::AllowAttribute, "a.rs", 1),
                (Kind::GlobImport, "a.rs", 2)
            ])
        );
    }

    #[test]
    fn a_tree_that_holds_exactly_the_ledger_passes() {
        let found = [finding(Kind::GlobImport, "a.rs", 1)];
        let ledger =
            Ledger::parse("[allow-attribute]\n[glob-import]\n\"a.rs\" = 1\n").expect("reads");
        let violations = compare(
            &count(&found),
            &found,
            Standing {
                ledger: &ledger,
                ceiling: &ceiling(1),
                enforced: &enforced(&[Kind::AllowAttribute, Kind::GlobImport]),
            },
        );
        assert!(violations.is_empty(), "{violations:#?}");
    }

    #[test]
    fn a_rise_names_every_finding_and_a_kind_without_debt_refuses_each() {
        let found = [
            finding(Kind::GlobImport, "a.rs", 1),
            finding(Kind::GlobImport, "a.rs", 5),
            finding(Kind::AllowAttribute, "b.rs", 3),
        ];
        let ledger =
            Ledger::parse("[allow-attribute]\n[glob-import]\n\"a.rs\" = 1\n").expect("reads");
        let violations = compare(
            &count(&found),
            &found,
            Standing {
                ledger: &ledger,
                ceiling: &ceiling(1),
                enforced: &enforced(&[Kind::AllowAttribute, Kind::GlobImport]),
            },
        );
        assert_eq!(violations.len(), 5, "{violations:#?}");
        assert_eq!(violations[0], "b.rs:3: allow-attribute: at 3");
        assert!(violations[1].contains("holds no debt anywhere"));
        assert_eq!(violations[2], "a.rs:1: glob-import: at 1");
        assert_eq!(violations[3], "a.rs:5: glob-import: at 5");
        assert!(violations[4].starts_with(
            "a.rs: 2 `glob-import` finding(s), and docs/strictness/lints.toml holds 1."
        ));
    }

    #[test]
    fn slack_in_the_ledger_and_a_ceiling_that_does_not_match_are_refused() {
        let ledger = Ledger::parse("[glob-import]\n\"a.rs\" = 2\n").expect("reads");
        let found = [finding(Kind::GlobImport, "a.rs", 1)];
        let violations = compare(
            &count(&found),
            &found,
            Standing {
                ledger: &ledger,
                ceiling: &ceiling(3),
                enforced: &enforced(&[Kind::GlobImport]),
            },
        );
        assert_eq!(violations.len(), 2, "{violations:#?}");
        assert!(violations[0].contains("holds 2 `glob-import` finding(s) for a.rs, which has 1"));
        assert!(violations[1].contains("holds 3, and docs/strictness/lints.toml totals 2"));
    }

    #[test]
    fn a_table_is_held_to_its_kind_being_enforced_in_both_directions() {
        let ledger = Ledger::parse("[unit-error]\n").expect("reads");
        let violations = compare(
            &Counts::new(),
            &[],
            Standing {
                ledger: &ledger,
                ceiling: &ceiling(0),
                enforced: &enforced(&[Kind::GlobImport]),
            },
        );
        assert_eq!(violations.len(), 2, "{violations:#?}");
        assert!(violations[0].contains("`glob-import` is enforced and has no table"));
        assert!(violations[1].contains("holds a table for `unit-error`"));
    }

    #[test]
    fn a_bless_lowers_and_removes_rows_and_refuses_one_that_rises_or_appears() {
        let ledger = Ledger::parse(&format!(
            "{PREAMBLE}[allow-attribute]\n\"x.rs\" = 1\n\n[glob-import]\n\"a.rs\" = 2\n\"b.rs\" = 1\n"
        ))
        .expect("reads");
        let kinds = enforced(&[Kind::AllowAttribute, Kind::GlobImport]);
        let lowered = counts(&[(Kind::GlobImport, "a.rs", 1), (Kind::GlobImport, "b.rs", 1)]);
        let blessed = bless(&lowered, &ledger, &ceiling(4), &kinds).expect("blessed");
        assert_eq!(
            blessed.render(),
            format!("{PREAMBLE}[allow-attribute]\n\n[glob-import]\n\"a.rs\" = 1\n\"b.rs\" = 1\n")
        );

        let moved = counts(&[(Kind::GlobImport, "a.rs", 1), (Kind::GlobImport, "c.rs", 1)]);
        let refused = bless(&moved, &ledger, &ceiling(4), &kinds)
            .expect_err("a new row is refused though the kind's total falls");
        assert_eq!(refused.len(), 1, "{refused:#?}");
        assert!(
            refused[0].starts_with(
                "c.rs would hold 1 `glob-import` finding(s), and docs/strictness/lints.toml holds 0;"
            ),
            "{refused:#?}"
        );
        assert!(refused[0].contains("move that file's row to c.rs by hand"));

        let swapped = counts(&[(Kind::GlobImport, "a.rs", 3)]);
        let raised = bless(&swapped, &ledger, &ceiling(4), &kinds)
            .expect_err("a row that rises is refused though the kind's total holds");
        assert_eq!(raised.len(), 1, "{raised:#?}");
        assert!(raised[0].starts_with("a.rs would hold 3 `glob-import` finding(s)"));

        let emptied = bless(&counts(&[]), &ledger, &ceiling(0), &kinds).expect("blessed");
        assert_eq!(emptied.total(), 0);
        let above = bless(&lowered, &ledger, &ceiling(1), &kinds).expect_err("refused");
        assert_eq!(above.len(), 1, "{above:#?}");
        assert!(above[0].contains("never raises the ceiling"), "{above:#?}");
    }

    #[test]
    fn a_bless_refuses_a_kind_that_was_never_introduced_or_is_not_enforced() {
        let ledger = Ledger::parse("[unit-error]\n").expect("reads");
        let refused = bless(
            &Counts::new(),
            &ledger,
            &ceiling(0),
            &enforced(&[Kind::GlobImport]),
        )
        .expect_err("refused");
        assert_eq!(refused.len(), 2, "{refused:#?}");
        assert!(refused[0].contains("`--introduce glob-import`"));
        assert!(refused[1].contains("holds a table for `unit-error`"));
    }

    #[test]
    fn a_kind_is_introduced_once_with_its_debt_and_nothing_else() {
        let ledger = Ledger::parse("[glob-import]\n\"a.rs\" = 1\n").expect("reads");
        let now = counts(&[
            (Kind::GlobImport, "a.rs", 3),
            (Kind::AllowAttribute, "b.rs", 2),
        ]);
        let kinds = enforced(&[Kind::AllowAttribute, Kind::GlobImport]);
        let introduced = introduce(
            Kind::AllowAttribute,
            &now,
            Standing {
                ledger: &ledger,
                ceiling: &ceiling(1),
                enforced: &kinds,
            },
        )
        .expect("introduced");
        assert_eq!(
            introduced.render(),
            "[allow-attribute]\n\"b.rs\" = 2\n\n[glob-import]\n\"a.rs\" = 1\n",
            "the rise in `glob-import` is not blessed by introducing another kind"
        );
        assert_eq!(introduced.total(), 3);

        let again = introduce(
            Kind::AllowAttribute,
            &now,
            Standing {
                ledger: &introduced,
                ceiling: &ceiling(3),
                enforced: &kinds,
            },
        )
        .expect_err("refused");
        assert!(again.contains("already has a table"), "{again}");
        let emptied =
            Ledger::parse("[allow-attribute]\n[glob-import]\n\"a.rs\" = 1\n").expect("reads");
        let hard = introduce(
            Kind::AllowAttribute,
            &now,
            Standing {
                ledger: &emptied,
                ceiling: &ceiling(1),
                enforced: &kinds,
            },
        )
        .expect_err("a kind whose debt reached zero stays hard");
        assert!(hard.contains("already has a table"), "{hard}");
        let pending = introduce(
            Kind::UnitError,
            &now,
            Standing {
                ledger: &ledger,
                ceiling: &ceiling(1),
                enforced: &kinds,
            },
        )
        .expect_err("refused");
        assert!(
            pending.contains("xtask/src/lints/rules/results.rs"),
            "{pending}"
        );
        let unsettled = introduce(
            Kind::AllowAttribute,
            &now,
            Standing {
                ledger: &ledger,
                ceiling: &ceiling(7),
                enforced: &kinds,
            },
        )
        .expect_err("refused");
        assert!(unsettled.contains("settle the two"), "{unsettled}");
    }
}
