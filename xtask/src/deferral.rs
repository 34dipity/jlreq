// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare the coverage ledger with the inventory and the cases under [ADR 0013](../../docs/adr/0013-rules-are-addressed-by-specification-address.md).
//!
//! Each rule has one entry.
//! An owned rule needs a case, and every case credits only owned rules.
//! An editorial or non-observable entry must cite the specification.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use crate::shared::{self, array_header, basic_string, before_comment};

/// The ledger, relative to the workspace root.
pub(crate) const LEDGER: &str = "docs/conformance-deferrals.toml";

/// An observable rule with a case in the suite.
const OWNED: &str = "owned";

/// A specification statement that gives editorial guidance rather than a layout result.
const EDITORIAL: &str = "editorial";

/// A statement whose required distinction is absent from the black-box input or output.
const NON_OBSERVABLE: &str = "non-observable";

/// The three states the ledger can record, and no others.
const TABLES: [&str; 3] = [OWNED, EDITORIAL, NON_OBSERVABLE];

/// Every entry carries the address and the reason for its classification.
const CLASSIFICATION_KEYS: [&str; 2] = ["rule", "why"];

/// The vendored primary specification a final classification identifies in its evidence.
const PRIMARY_SPEC: &str = "spec/snapshot/index.html";

/// A classification and its source line.
#[derive(Debug)]
struct Entry {
    /// The table identifies the classification.
    table: &'static str,
    /// The rule, as a canonical address.
    rule: String,
    /// The line the table opens on, so a finding names it.
    line: usize,
}

/// Everything `docs/conformance-deferrals.toml` states.
#[derive(Debug, Default)]
pub(crate) struct Ledger {
    /// Whether the file exists at all.
    /// An absent ledger is not an empty one.
    present: bool,
    /// The entries of all three tables, in the order the file writes them.
    entries: Vec<Entry>,
    /// What the reader could not read, one message per malformed thing.
    problems: Vec<String>,
}

/// What the cross-file checks compare the ledger against.
#[derive(Debug, Clone, Copy)]
struct Reference<'a> {
    /// Every address the rule inventory names, when it has been generated.
    inventory: Option<&'a BTreeSet<String>>,
    /// Addresses covered by the suite, including the members of each family.
    /// A missing set records that the caller has not read the suite.
    covered: Option<&'a BTreeSet<&'a str>>,
}

impl Ledger {
    /// Read the ledger, or record that it is not there.
    pub(crate) fn read(root: &Path) -> io::Result<Self> {
        let path = root.join(LEDGER);
        if !fs::metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
            return Ok(Self::default());
        }
        Ok(Self::of(&fs::read_to_string(path)?))
    }

    /// The ledger one file's text states.
    ///
    /// Separate from `read` so that a fixture goes through the same reader the committed file does, here and in `conform`'s tests.
    pub(crate) fn of(text: &str) -> Self {
        let (entries, problems) = parse(text);
        Self {
            present: true,
            entries,
            problems,
        }
    }

    /// Collect the valid addresses across all categories.
    fn rules(&self) -> BTreeSet<&str> {
        self.entries
            .iter()
            .filter(|entry| is_address(&entry.rule))
            .map(|entry| entry.rule.as_str())
            .collect()
    }

    /// Rules that require a case in the suite.
    pub(crate) fn owned(&self) -> BTreeSet<&str> {
        self.entries
            .iter()
            .filter(|entry| entry.table == OWNED && is_address(&entry.rule))
            .map(|entry| entry.rule.as_str())
            .collect()
    }

    /// Rules resolved by an evidence-bearing editorial or non-observable classification.
    pub(crate) fn classified(&self) -> BTreeSet<&str> {
        self.entries
            .iter()
            .filter(|entry| {
                matches!(entry.table, EDITORIAL | NON_OBSERVABLE) && is_address(&entry.rule)
            })
            .map(|entry| entry.rule.as_str())
            .collect()
    }

    /// Every way this file can be wrong, in one pass.
    pub(crate) fn check(
        &self,
        inventory: Option<&BTreeSet<String>>,
        covered: Option<&BTreeSet<&str>>,
    ) -> Vec<String> {
        let reference = Reference { inventory, covered };
        if !self.present {
            return vec![format!(
                "{LEDGER} is missing. Record the coverage of each inventoried rule (ADR 0013)."
            )];
        }
        let mut found = self.problems.clone();
        for entry in &self.entries {
            found.extend(examine_entry(entry, reference));
        }
        found.extend(self.unrecorded(reference));
        found
    }

    /// The ledger must acknowledge every observable rule in the suite.
    fn unrecorded(&self, reference: Reference<'_>) -> Vec<String> {
        let Some(covered) = reference.covered else {
            return Vec::new();
        };
        let owned = self.owned();
        let missing: Vec<&&str> = covered
            .iter()
            .filter(|rule| !owned.contains(*rule))
            .collect();
        if missing.is_empty() {
            return Vec::new();
        }
        vec![format!(
            "{LEDGER}: {count} rule(s) with cases have no `[[{OWNED}]]` entry: {missing:?}",
            count = missing.len()
        )]
    }

    /// Count the rules in each category independently of the case totals.
    pub(crate) fn census(&self, inventory: Option<&BTreeSet<String>>) -> String {
        if !self.present {
            return format!("{LEDGER} does not exist");
        }
        let count = |table| {
            self.entries
                .iter()
                .filter(|entry| entry.table == table && is_address(&entry.rule))
                .count()
        };
        let total = inventory.map_or_else(String::new, |rules| {
            format!(" of {} inventoried rules", rules.len())
        });
        format!(
            "{LEDGER} records {}{total} ({} owned, {} editorial, {} non-observable)",
            self.rules().len(),
            count(OWNED),
            count(EDITORIAL),
            count(NON_OBSERVABLE)
        )
    }
}

/// Match each canonical address to the inventory and check the evidence from cases.
fn examine_entry(entry: &Entry, reference: Reference<'_>) -> Vec<String> {
    let Entry { table, rule, line } = entry;
    let mut found = Vec::new();
    if !is_address(rule) {
        found.push(format!(
            "{LEDGER}:{line}: names `{rule}`, which is not a specification address in the \
             canonical rendering (ADR 0013: `3.1.9`, `B.2#3`, `B.1@cl-05,cl-05`)"
        ));
    } else if reference
        .inventory
        .is_some_and(|inventory| !inventory.contains(rule.as_str()))
    {
        found.push(format!(
            "{LEDGER}:{line}: names rule `{rule}`, which the rule inventory does not \
             contain (ADR 0013)"
        ));
    }
    let Some(covered) = reference.covered else {
        return found;
    };
    if matches!(*table, EDITORIAL | NON_OBSERVABLE) && covered.contains(rule.as_str()) {
        found.push(format!(
            "{LEDGER}:{line}: classifies rule `{rule}` under `[[{table}]]`, but a \
             conformance case already observes it; remove or revise the contradicted \
             classification"
        ));
    }
    if *table == OWNED && !covered.contains(rule.as_str()) {
        found.push(format!(
            "{LEDGER}:{line}: no conformance case covers owned rule `{rule}` (ADR 0013)"
        ));
    }
    found
}

/// Whether the text is a rule address in the canonical rendering ADR 0013 fixes.
fn is_address(text: &str) -> bool {
    shared::address(text).is_some_and(|parsed| parsed.to_string() == text)
}

/// One table of the ledger under construction.
#[derive(Debug)]
struct Draft {
    /// The name of the current table.
    table: &'static str,
    /// The line the table header sits on.
    line: usize,
    /// The keys read so far.
    values: BTreeMap<String, String>,
}

/// Read each table as a set of single-line basic strings.
fn parse(text: &str) -> (Vec<Entry>, Vec<String>) {
    let mut entries = Vec::new();
    let mut problems = Vec::new();
    let mut draft: Option<Draft> = None;

    for (line, raw) in (1_usize..).zip(text.lines()) {
        let content = before_comment(raw).trim();
        if content.is_empty() {
            continue;
        }
        if content.starts_with('[') {
            close(draft.take(), &mut entries, &mut problems);
            draft = open(content, line, &mut problems);
            continue;
        }
        read_key(content, line, draft.as_mut(), &mut problems);
    }
    close(draft.take(), &mut entries, &mut problems);
    (entries, problems)
}

/// Open a table, or say that the file has no such table.
fn open(content: &str, line: usize, problems: &mut Vec<String>) -> Option<Draft> {
    if let Some(table) = TABLES
        .into_iter()
        .find(|table| array_header(content) == Some(table))
    {
        return Some(Draft {
            table,
            line,
            values: BTreeMap::new(),
        });
    }
    problems.push(format!(
        "{LEDGER}:{line}: `{content}` is not a table this file has; the schema is \
         `[[{OWNED}]]`, `[[{EDITORIAL}]]`, `[[{NON_OBSERVABLE}]]` and \
         nothing else"
    ));
    None
}

/// Read one `key = "value"` line into the table it belongs to.
fn read_key(content: &str, line: usize, draft: Option<&mut Draft>, problems: &mut Vec<String>) {
    let Some((key, rest)) = content.split_once('=') else {
        problems.push(format!(
            "{LEDGER}:{line}: `{content}` is neither a table header nor a `key = \"value\"` line"
        ));
        return;
    };
    let key = key.trim();
    let Some(draft) = draft else {
        problems.push(format!(
            "{LEDGER}:{line}: `{key}` sits outside a recognized ledger table; \
             this file has no top-level keys"
        ));
        return;
    };
    let keys = CLASSIFICATION_KEYS;
    if !keys.contains(&key) {
        problems.push(format!(
            "{LEDGER}:{line}: `{key}` is not a key of `[[{table}]]`; the schema is {keys:?} \
             and nothing else",
            table = draft.table
        ));
        return;
    }
    let Some(value) = basic_string(rest) else {
        problems.push(format!(
            "{LEDGER}:{line}: `{key}` is not a one-line basic string; this reader accepts no \
             other form, so that a value it cannot read is a finding rather than a silence"
        ));
        return;
    };
    if draft
        .values
        .insert(key.to_owned(), value.to_owned())
        .is_some()
    {
        problems.push(format!(
            "{LEDGER}:{line}: `{key}` is written twice in one `[[{}]]` table",
            draft.table
        ));
    }
}

/// Check the evidence before recording a rule.
fn close(draft: Option<Draft>, entries: &mut Vec<Entry>, problems: &mut Vec<String>) {
    let Some(draft) = draft else { return };
    let line = draft.line;
    let missing: Vec<&str> = CLASSIFICATION_KEYS
        .iter()
        .copied()
        .filter(|key| {
            draft
                .values
                .get(*key)
                .is_none_or(|value| value.trim().is_empty())
        })
        .collect();
    if !missing.is_empty() {
        problems.push(format!(
            "{LEDGER}:{line}: `[[{table}]]` has no {missing:?}",
            table = draft.table
        ));
        return;
    }
    if matches!(draft.table, EDITORIAL | NON_OBSERVABLE)
        && !draft.values.get("why").is_some_and(|why| {
            why.split_whitespace().any(|word| {
                word.trim_start_matches(['(', '`'])
                    .trim_end_matches([',', '.', ':', ')', '`'])
                    == PRIMARY_SPEC
            })
        })
    {
        problems.push(format!(
            "{LEDGER}:{line}: `[[{}]]` must cite `{PRIMARY_SPEC}` in `why`",
            draft.table
        ));
        return;
    }
    let rule = draft.values.get("rule").cloned().unwrap_or_default();
    if let Some(twin) = entries.iter().find(|entry| entry.rule == rule) {
        problems.push(format!(
            "{LEDGER}:{line}: rule `{rule}` is already named on line {first}, under \
             `[[{first_table}]]`",
            first = twin.line,
            first_table = twin.table
        ));
        return;
    }
    entries.push(Entry {
        table: draft.table,
        rule,
        line,
    });
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{Ledger, is_address, parse};
    use crate::shared;

    /// A ledger with two rules covered by cases.
    const LEDGER: &str = r#"
# A comment, and a `[[owned]]` inside it is prose.
[[owned]]
rule = "3.1.9"
why = "The amount at the line end is another rule's answer."

[[owned]]
rule = "B.2#3"
why = "Two conditional spaces rather than one amount."
"#;

    /// An inventory holding both fixture rules.
    fn inventory() -> BTreeSet<String> {
        ["3.1.9", "B.2#3"]
            .iter()
            .map(|address| (*address).to_owned())
            .collect()
    }

    fn examine(ledger: &Ledger, covered: &BTreeSet<&str>) -> Vec<String> {
        ledger.check(Some(&inventory()), Some(covered))
    }

    #[test]
    fn counts_include_cases_and_both_kinds_of_exceptions() {
        let ledger = Ledger::of(
            r#"[[owned]]
rule = "3.1.9"
why = "A case exercises the rule."
[[editorial]]
rule = "B.2#3"
why = "See the advice in spec/snapshot/index.html."
"#,
        );
        assert!(
            ledger
                .census(Some(&inventory()))
                .contains("2 of 2 inventoried rules (1 owned, 1 editorial, 0 non-observable)")
        );
    }

    #[test]
    fn a_complete_suite_needs_no_roadmap() {
        let ledger = Ledger::of(LEDGER);
        let covered = BTreeSet::from(["3.1.9", "B.2#3"]);
        let found = examine(&ledger, &covered);
        assert_eq!(found, Vec::<String>::new());
        assert_eq!(ledger.owned(), covered);
        assert_eq!(ledger.rules(), covered);
    }

    #[test]
    fn obsolete_schedule_entries_are_rejected() {
        let (_, problems) = parse(&LEDGER.replace("[[owned]]", "[[deferred]]"));
        assert!(
            problems
                .iter()
                .any(|message| message.contains("is not a table"))
        );
    }

    #[test]
    fn a_non_observable_rule_cannot_also_have_a_case() {
        let source = r#"
[[non-observable]]
rule = "3.1.9"
why = "The Note in spec/snapshot/index.html leaves the result implementation-defined, so no black-box output is required."
"#;
        let ledger = Ledger::of(source);
        let found = examine(&ledger, &BTreeSet::new());
        assert!(found.is_empty(), "{found:#?}");
        assert_eq!(ledger.classified(), BTreeSet::from(["3.1.9"]));
        let census = ledger.census(Some(&inventory()));
        assert!(census.contains("1 non-observable"), "{census}");

        let stale = examine(&ledger, &BTreeSet::from(["3.1.9"]));
        assert!(
            stale
                .iter()
                .any(|message| message.contains("classifies") && message.contains("case")),
            "an observable case and a non-observable classification contradict: {stale:#?}"
        );
    }

    #[test]
    fn the_reason_must_be_nonblank_and_cite_the_exact_specification_path() {
        let entry = |table, why| format!("[[{table}]]\nrule = \"3.1.9\"\nwhy = \"{why}\"\n");
        for blank in ["", "    ", "\u{3000}"] {
            let source = entry("owned", blank);
            assert!(parse(&source).0.is_empty());
        }
        for table in ["editorial", "non-observable"] {
            for wrong in [
                "old/spec/snapshot/index.html",
                "spec/snapshot/index.html.bak",
            ] {
                let source = entry(table, wrong);
                assert!(parse(&source).0.is_empty());
            }
            let source = entry(table, "See `spec/snapshot/index.html`, §3.1.9.");
            let (entries, problems) = parse(&source);
            assert!(problems.is_empty(), "{problems:#?}");
            assert_eq!(entries.len(), 1);
        }
    }

    #[test]
    fn a_final_classification_cites_the_primary_specification() {
        let source = r#"
[[editorial]]
rule = "3.1.9"
why = "This is advice for the author rather than a layout result."
"#;
        let (_, problems) = parse(source);
        assert!(
            problems
                .iter()
                .any(|message| message.contains("must cite `spec/snapshot/index.html`")),
            "a conclusion without a primary-source locator is not evidence-bearing: {problems:#?}"
        );
    }

    #[test]
    fn a_case_cannot_introduce_an_address_outside_the_inventory() {
        let unknown = LEDGER.replace("\"B.2#3\"", "\"B.2#4\"");
        let in_suite = BTreeSet::from(["3.1.9", "B.2#4"]);
        let found = examine(&Ledger::of(&unknown), &in_suite);
        assert_eq!(found.len(), 1);
        assert!(found.iter().any(|message| {
            message.contains("B.2#4") && message.contains("the rule inventory does not contain")
        }));
    }

    #[test]
    fn only_a_canonical_address_earns_coverage() {
        let malformed = LEDGER.replace("\"3.1.9\"", "\"3.1.9#\"");
        let ledger = Ledger::of(&malformed);
        let found = examine(&ledger, &BTreeSet::new());
        assert!(
            found
                .iter()
                .any(|message| message.contains("not a specification address")),
            "{found:#?}"
        );
        assert_eq!(
            ledger.owned(),
            BTreeSet::from(["B.2#3"]),
            "a malformed address earns no coverage"
        );
    }

    #[test]
    fn all_categories_use_just_the_address_and_reason() {
        for table in super::TABLES {
            let entry =
                format!("[[{table}]]\nrule = \"3.1.9\"\nwhy = \"See spec/snapshot/index.html.\"\n");
            assert!(parse(&entry).1.is_empty());
            let scheduled = format!("{entry}milestone = \"M2\"\n");
            assert!(
                parse(&scheduled)
                    .1
                    .iter()
                    .any(|message| message.contains("`milestone` is not a key"))
            );
        }
    }

    #[test]
    fn the_reader_rejects_missing_repeated_and_unknown_keys() {
        let cases = [
            ("rule = \"3.1.9\"\n", "sits outside"),
            ("[[owned]]\nrule = \"3.1.9\"\n", "has no"),
            (
                "[[pending]]\nrule = \"3.1.9\"\nwhy = \"a\"\n",
                "is not a table this file has",
            ),
            (
                "[[owned]]\nrule = \"3.1.9\"\nwhy = \"a\"\nnote = \"b\"\n",
                "is not a key of",
            ),
            (
                "[[owned]]\nrule = \"3.1.9\"\nwhy = 3\n",
                "not a one-line basic string",
            ),
            (
                "[[owned]]\nrule = \"3.1.9\"\nrule = \"B.2#3\"\nwhy = \"a\"\n",
                "written twice",
            ),
            (
                "[[owned]]\nrule = \"3.1.9\"\nwhy = \"a\"\n\
                 [[owned]]\nrule = \"3.1.9\"\nwhy = \"b\"\n",
                "is already named",
            ),
            (
                "[[owned]]\nrule = \"3.1.9\"\nwhy = \"a\"\n\
                 [[editorial]]\nrule = \"3.1.9\"\nwhy = \"See spec/snapshot/index.html.\"\n",
                "is already named on line 1, under `[[owned]]`",
            ),
        ];
        for (source, expected) in cases {
            let (_, problems) = parse(source);
            assert!(
                problems.iter().any(|message| message.contains(expected)),
                "`{expected}` was not reported for `{source}`: {problems:#?}"
            );
        }
    }

    #[test]
    fn every_owned_rule_needs_a_case() {
        let ledger = Ledger::of(LEDGER);
        let found = examine(&ledger, &BTreeSet::from(["B.2#3"]));
        assert!(
            found
                .iter()
                .any(|message| message.contains("no conformance case covers owned rule `3.1.9`"))
        );
    }

    #[test]
    fn a_covered_rule_requires_an_entry() {
        let found = examine(&Ledger::of(LEDGER), &BTreeSet::from(["B.1@cl-05,cl-05"]));
        assert!(
            found
                .iter()
                .any(|message| message.contains("have no `[[owned]]` entry")),
            "{found:#?}"
        );
    }

    #[test]
    fn a_ledger_the_caller_has_read_no_cases_against_is_judged_on_its_own_terms() {
        let ledger = Ledger::of(LEDGER);
        let found = ledger.check(Some(&inventory()), None);
        assert!(
            found.is_empty(),
            "`None` is a check that did not run rather than a suite covering nothing, so \
             neither the stale half nor the owned half answers from a directory nobody \
             opened: {found:#?}"
        );
    }

    #[test]
    fn an_absent_ledger_is_not_an_empty_one() {
        let ledger = Ledger::default();
        let found = examine(&ledger, &BTreeSet::new());
        assert!(
            found.iter().any(|message| message.contains("is missing")),
            "{found:#?}"
        );
        assert!(ledger.census(None).contains("does not exist"));
    }

    #[test]
    fn an_address_is_the_canonical_rendering() {
        assert!(is_address("3.1.9") && is_address("B") && is_address("B.2#3"));
        assert!(!is_address("3.01.9") && !is_address("§3.1.9") && !is_address(""));
    }

    #[test]
    fn the_repository_as_it_stands_has_nothing_to_object_to() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        let ledger = Ledger::read(&root).expect("the ledger is readable");
        let found = ledger.check(None, None);
        assert!(found.is_empty(), "{found:#?}");
        assert!(
            !ledger.owned().is_empty(),
            "the completed ledger keeps its covered-rule obligations"
        );
    }
}
