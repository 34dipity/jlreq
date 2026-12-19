// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What `proofs/lean/THEOREMS.toml` states and what the audit reported, read into the terms the gate compares.
//!
//! The catalogue is read by hand, like every control file `xtask` reads, in the one form it is written in: `[[theorem]]` headers, whole-line `#` comments, and one `key = value` to a line, where every value is a one-line basic string except `exported`, which is `true`.
//! A line in any other form is a finding rather than a line passed over, because what the reader skipped the gate would never compare.

use std::collections::BTreeMap;

use crate::shared;

/// Where the catalogue is, from the repository root.
pub(super) const CATALOGUE: &str = "proofs/lean/THEOREMS.toml";

/// The header every entry opens with.
const HEADER: &str = "[[theorem]]";

/// The keys whose values are strings, which every entry states once each.
const STRINGS: [&str; 9] = [
    "name",
    "module",
    "statement",
    "type",
    "model",
    "spec",
    "witness",
    "rust",
    "vectors",
];

/// The one key whose value is not a string, and the one value it may have: every entry is an exported theorem.
const EXPORTED: &str = "exported";

/// What an entry's `rust` or `vectors` says when the theorem has no Rust function or no vectors.
pub(super) const NONE: &str = "none";

/// The axioms a theorem may rest on, which the audit holds every declaration to as well.
pub(super) const ALLOWED: [&str; 3] = ["propext", "Classical.choice", "Quot.sound"];

/// One exported theorem, as the catalogue states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    /// The line of the catalogue its header is on.
    pub(super) line: usize,
    /// Its full name: `Jlreq.Contract.halfRoundedUp_ceil`.
    pub(super) name: String,
    /// The module that declares it: `Jlreq.Contract.Basic`.
    pub(super) module: String,
    /// Its binders and its type, as its source writes them with every run of whitespace made one space.
    pub(super) statement: String,
    /// Its type as the kernel holds it, as the audit prints it under `pp.all`: every instance, implicit argument and universe spelled out, and no notation.
    pub(super) elaborated: String,
    /// The full name of the definition of the library it is about, which its type names and the oracle evaluates into its vectors: `Jlreq.Contract.halfRoundedUp`.
    pub(super) model: String,
    /// What it formalizes: a JLReq address, or a document under `docs/`.
    pub(super) spec: String,
    /// The full name of the private theorem in the same module that shows its hypotheses can hold together.
    pub(super) witness: String,
    /// The Rust function it is about, or `none`.
    pub(super) rust: String,
    /// The file under `proofs/lean/vectors/` that a test of that function reads, or `none`.
    pub(super) vectors: String,
}

/// One entry being read: the line of its header, and each key it has stated with the value and the line.
#[derive(Debug)]
struct Open {
    /// The line of the header.
    line: usize,
    /// Every string key stated so far.
    strings: BTreeMap<String, String>,
    /// Whether `exported = true` has been stated.
    exported: bool,
}

/// Every entry of the catalogue `text`, with a finding for every line the reader does not read as one and every entry that does not state each key once.
pub(super) fn entries(text: &str, findings: &mut Vec<String>) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut open: Option<Open> = None;
    for (number, line) in (1_usize..).zip(text.lines()) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == HEADER {
            if let Some(done) = open.take() {
                entries.extend(close(done, findings));
            }
            open = Some(Open {
                line: number,
                strings: BTreeMap::new(),
                exported: false,
            });
            continue;
        }
        match open.as_mut() {
            Some(entry) => field(entry, number, line, findings),
            None => findings.push(format!(
                "{CATALOGUE}:{number}: stands before the first `{HEADER}`, so no entry holds it"
            )),
        }
    }
    if let Some(done) = open {
        entries.extend(close(done, findings));
    }
    entries
}

/// Read one `key = value` line into the entry being read.
fn field(entry: &mut Open, number: usize, line: &str, findings: &mut Vec<String>) {
    let Some((key, value)) = line.split_once('=') else {
        findings.push(format!(
            "{CATALOGUE}:{number}: is not `key = value`, and the reader reads nothing else"
        ));
        return;
    };
    let key = key.trim();
    if key == EXPORTED {
        if value.trim() == "true" && !entry.exported {
            entry.exported = true;
        } else {
            findings.push(format!(
                "{CATALOGUE}:{number}: `{EXPORTED}` is stated once, as `true`: every entry is a theorem the library exports, and a lemma it does not export is private in its source"
            ));
        }
        return;
    }
    if !STRINGS.contains(&key) {
        findings.push(format!(
            "{CATALOGUE}:{number}: `{key}` is not a key an entry has; the keys are {}, and `{EXPORTED}`",
            STRINGS.join(", ")
        ));
        return;
    }
    let Some(text) = shared::basic_string(value).filter(|text| !text.contains('\\')) else {
        findings.push(format!(
            "{CATALOGUE}:{number}: `{key}` is not one basic string without an escape"
        ));
        return;
    };
    if entry
        .strings
        .insert(key.to_owned(), text.to_owned())
        .is_some()
    {
        findings.push(format!(
            "{CATALOGUE}:{number}: states `{key}` a second time"
        ));
    }
}

/// The entry `open` has read, when it stated every key.
fn close(open: Open, findings: &mut Vec<String>) -> Option<Entry> {
    let Open {
        line,
        mut strings,
        exported,
    } = open;
    let missing: Vec<&str> = STRINGS
        .iter()
        .copied()
        .filter(|key| !strings.contains_key(*key))
        .chain((!exported).then_some(EXPORTED))
        .collect();
    if !missing.is_empty() {
        findings.push(format!(
            "{CATALOGUE}:{line}: the entry states no {}",
            missing.join(", no ")
        ));
        return None;
    }
    let mut take = |key: &str| strings.remove(key).unwrap_or_default();
    Some(Entry {
        line,
        name: take("name"),
        module: take("module"),
        statement: take("statement"),
        elaborated: take("type"),
        model: take("model"),
        spec: take("spec"),
        witness: take("witness"),
        rust: take("rust"),
        vectors: take("vectors"),
    })
}

/// One line of the audit's report: a theorem the library exports, the axioms it rests on, its type, and its witnesses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Audited {
    /// The theorem's full name.
    pub(super) name: String,
    /// The axioms it rests on, as the audit lists them.
    pub(super) axioms: Vec<String>,
    /// Its type as the kernel holds it, printed under `pp.all` on one line.
    pub(super) elaborated: String,
    /// Every private theorem of the library whose proof applies it to as many arguments as it takes, by the name its source gave it.
    pub(super) witnesses: Vec<String>,
}

/// The items of one comma-separated column of the report, of which there may be none.
fn items(column: &str) -> Vec<String> {
    column
        .split(',')
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Every theorem the audit's report `text` lists, with a finding for a line it does not read and for an axiom outside [`ALLOWED`].
///
/// The audit already exits 1 on such an axiom; this reads the report the gate was handed, so a report written by another build than the one that passed is not taken on trust.
pub(super) fn audited(report: &str, text: &str, findings: &mut Vec<String>) -> Vec<Audited> {
    let mut found = Vec::new();
    for (number, line) in (1_usize..).zip(text.lines()) {
        let columns: Vec<&str> = line.split('\t').collect();
        let [name, axioms, elaborated, witnesses] = columns.as_slice() else {
            findings.push(format!(
                "{report}:{number}: is not four columns, a theorem, its axioms, its type and its witnesses, which is every line the audit prints"
            ));
            continue;
        };
        if name.is_empty() || elaborated.is_empty() {
            findings.push(format!(
                "{report}:{number}: names no theorem or prints no type, and the audit prints both for every theorem"
            ));
            continue;
        }
        if elaborated.starts_with("failed to pretty print expression") {
            findings.push(format!(
                "{report}:{number}: Lean failed to print the type of `{name}`"
            ));
            continue;
        }
        let axioms = items(axioms);
        for axiom in axioms
            .iter()
            .filter(|axiom| !ALLOWED.contains(&axiom.as_str()))
        {
            findings.push(format!(
                "{report}:{number}: `{name}` rests on `{axiom}`, which is not one of {}",
                ALLOWED.join(", ")
            ));
        }
        found.push(Audited {
            name: (*name).to_owned(),
            axioms,
            elaborated: (*elaborated).to_owned(),
            witnesses: items(witnesses),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Audited, Entry, audited, entries};

    /// One well-formed entry, with `extra` lines after its fields.
    fn entry(extra: &str) -> String {
        format!(
            "# SPDX header and prose.\n\n[[theorem]]\nname = \"Jlreq.A.t\"\nmodule = \"Jlreq.A\"\nstatement = \"(v : Int) : v = v\"\ntype = \"∀ (v : Int), @Eq.{{1}} Int v v\"\nmodel = \"Jlreq.A.half\"\nspec = \"3.3.8\"\nwitness = \"Jlreq.A.t_witness\"\nrust = \"half_rounded_up\"\nvectors = \"half_rounded_up.tsv\"\nexported = true\n{extra}"
        )
    }

    #[test]
    fn an_entry_is_read_with_every_key_it_states() {
        let mut findings = Vec::new();
        let read = entries(&entry(""), &mut findings);
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(
            read,
            [Entry {
                line: 3,
                name: "Jlreq.A.t".to_owned(),
                module: "Jlreq.A".to_owned(),
                statement: "(v : Int) : v = v".to_owned(),
                elaborated: "∀ (v : Int), @Eq.{1} Int v v".to_owned(),
                model: "Jlreq.A.half".to_owned(),
                spec: "3.3.8".to_owned(),
                witness: "Jlreq.A.t_witness".to_owned(),
                rust: "half_rounded_up".to_owned(),
                vectors: "half_rounded_up.tsv".to_owned(),
            }]
        );
    }

    #[test]
    fn a_line_the_reader_does_not_read_is_a_finding() {
        for (extra, expected) in [
            ("name = \"again\"\n", "states `name` a second time"),
            ("exported = true\n", "`exported` is stated once, as `true`"),
            ("shade = \"red\"\n", "`shade` is not a key an entry has"),
            ("witness\n", "is not `key = value`"),
            ("spec = 'x'\n", "`spec` is not one basic string"),
            ("spec = \"a\\\\b\"\n", "`spec` is not one basic string"),
        ] {
            let mut findings = Vec::new();
            entries(&entry(extra), &mut findings);
            assert!(
                findings.iter().any(|finding| finding.contains(expected)),
                "{extra}: {findings:?}"
            );
        }
        let mut findings = Vec::new();
        entries("name = \"x\"\n", &mut findings);
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains("before the first")),
            "{findings:?}"
        );
    }

    #[test]
    fn an_entry_missing_a_key_or_not_exported_is_not_read() {
        let mut findings = Vec::new();
        let read = entries(
            "[[theorem]]\nname = \"a\"\nexported = false\n[[theorem]]\nname = \"b\"\n",
            &mut findings,
        );
        assert!(read.is_empty(), "{read:?}");
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains(":3: `exported` is stated once")),
            "{findings:?}"
        );
        assert!(
            findings.iter().any(|finding| finding.contains(
                ":1: the entry states no module, no statement, no type, no model, no spec, no witness, no rust, no vectors, no exported"
            )),
            "{findings:?}"
        );
        assert_eq!(findings.len(), 3, "{findings:?}");
    }

    #[test]
    fn a_printer_failure_is_never_a_theorem_type() {
        let mut findings = Vec::new();
        let read = audited(
            "audit.tsv",
            "Jlreq.a\t\tTrue\t\nJlreq.b\tpropext\tfailed to pretty print expression (use 'set_option pp.rawOnError true' for raw representation)\tJlreq.w\n",
            &mut findings,
        );
        assert_eq!(read.len(), 1, "{read:?}");
        assert_eq!(
            findings,
            ["audit.tsv:2: Lean failed to print the type of `Jlreq.b`"]
        );
    }

    #[test]
    fn the_audit_report_is_read_line_by_line_and_held_to_the_allowlist() {
        let mut findings = Vec::new();
        let read = audited(
            "audit.tsv",
            "Jlreq.a\tpropext,Quot.sound\tTrue\tJlreq.w,Jlreq.v\nJlreq.b\t\tTrue\t\nJlreq.c\tsorryAx\tTrue\t\nno tab here\n\tpropext\tTrue\t\nJlreq.d\tpropext\n",
            &mut findings,
        );
        assert_eq!(
            read.iter()
                .map(|each| each.name.as_str())
                .collect::<Vec<_>>(),
            ["Jlreq.a", "Jlreq.b", "Jlreq.c"]
        );
        assert_eq!(
            read.first(),
            Some(&Audited {
                name: "Jlreq.a".to_owned(),
                axioms: vec!["propext".to_owned(), "Quot.sound".to_owned()],
                elaborated: "True".to_owned(),
                witnesses: vec!["Jlreq.w".to_owned(), "Jlreq.v".to_owned()],
            })
        );
        assert!(
            read.get(1)
                .is_some_and(|each| each.axioms.is_empty() && each.witnesses.is_empty()),
            "{read:?}"
        );
        assert_eq!(
            findings,
            [
                "audit.tsv:3: `Jlreq.c` rests on `sorryAx`, which is not one of propext, Classical.choice, Quot.sound",
                "audit.tsv:4: is not four columns, a theorem, its axioms, its type and its witnesses, which is every line the audit prints",
                "audit.tsv:5: names no theorem or prints no type, and the audit prints both for every theorem",
                "audit.tsv:6: is not four columns, a theorem, its axioms, its type and its witnesses, which is every line the audit prints",
            ]
        );
    }
}
