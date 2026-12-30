// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `vocabulary` gate: this repository spells a Japanese term the way the specification spells it, or says in writing why it does not.
//!
//! `CONTRIBUTING.md` requires terms of art to be used as loanwords with the kanji beside them.
//! `typos.toml`'s allowlist states of its own entries that "every entry is a term the specification chose, not a word this project misspelled".
//! `spec/derived/terms.tsv` is Appendix G — the document's own glossary — read into a table.
//! This gate is what holds the first two against the third.
//!
//! # What it was measured against
//!
//! §3.7.2 is "Furiwake Processing".
//! `term.furiwake` romanizes 振分け as `furiwake`.
//! `spec/derived/anchors.tsv` and `spec/derived/rules.tsv`, both generated from the same vendored snapshot, carried `furiwake_processing` and `FURIWAKE_PROCESSING`.
//! The handwritten half of the repository spelled the same construct `furawake` — in its public API, in five documented error codes, in the published protocol schema, in two conformance case identifiers, in a golden's file name, and in both independent reference engines.
//! 390 occurrences across 64 files, for the whole of 0.1.0's development, with `engines/ocaml/lib/paragraph.ml` quoting the specification correctly on line 318 and paraphrasing it wrongly on line 319.
//!
//! Every other gate in this workspace was green throughout.
//! Nothing compared the generated half of the repository with the handwritten half, so nothing could have been otherwise.
//!
//! # The four statements
//!
//! **A declared term is spelled as the specification spells it.** Every `[[spec]]` entry of `docs/vocabulary.toml` names a glossary anchor, and its `term` must be that glossary row's romanization, one of that romanization's words, or its English name — folded to the ASCII an identifier can be written in.
//! An entry claiming a spelling the glossary does not carry is the violation this gate exists for.
//!
//! **A declared term is used.** A declaration naming a spelling nothing writes is a claim about the repository that the repository has already stopped making, and it expires by itself the same way a conformance deferral does: deleting it is the reviewable act.
//!
//! **Nothing writes a near-miss of a romanization.** For every romanization the glossary carries, any token in the repository one edit away from it — and not itself a term the glossary or the ledger names — is reported.
//! That is what `furawake` is: one edit from `furiwake`, written 390 times, and recognized by no list anywhere in the workspace.
//!
//! **Nothing respells a Japanese term.** For every glossary term written with kana, the kanji skeleton is computed, and a repository writing that skeleton where the specification never writes it standalone is reported: 添字 for 添え字, 振分 for 振分け,
//! 字取 for 字取り.
//! The "never writes it standalone" test is what keeps this from firing on 行末, which the specification writes both bare and inside 行末そろえ.
//!
//! # What is deliberately not attempted
//!
//! This gate does not try to decide whether an arbitrary token is romanized Japanese.
//! That question has no mechanical answer, and a gate that guessed would either flag half the English in the repository or flag nothing.
//! It compares against a list instead, and the list is the specification's own.
//!
//! So the ledger has a second table and a third.
//! `[[house]]` is a spelling this project coined, carrying the specification address it stands for and why no term of the glossary serves — `tcy` for 縦中横 in a trace event name, `mojikumi` for a JIS X 4051 term JLReq never romanizes.
//! `[[english]]` is an ordinary English word that happens to sit one edit from a romanization and is not a misspelling of it — `chosen` beside `chōsei`, `points` beside `pointo`.
//! Both are small, both are reviewable, and both fail closed: a new near-miss is a violation until somebody writes down which of the three it is.
//!
//! # The two statements about naming that ride along
//!
//! A construct's name reaches a reader through four independent surfaces — the core's frozen `Construct::kind()` projection, the published protocol schema, the conformance reader's own list, and the trace's event kinds — and nothing held them equal.
//! They had drifted into five different spellings of the same five constructs.
//! This gate holds them identical, because a vocabulary that is correct in one layer and wrong in the next is not a vocabulary.
//!
//! And every rule address the trace emits must be one `spec/derived/rules.tsv` inventories.
//! ADR 0013 makes an address the way a rule is cited; an address that resolves to nothing,
//! or to a different section than the conformance suite cites for the same construct, is a citation to something that was never read.
//! The trace attributed 割注 and 振分け to §3.3.2 — the section about which characters ruby is attached to — while the suite cited §3.4 and §3.7.2 for the same two constructs, and the wrong address was baked into a golden.
//!
//! The reader is hand-rolled, as every reader `xtask` has for a data format this repository writes is.
//!
//! See `docs/vocabulary.toml`, `spec/derived/terms.tsv`, `docs/adr/0013` and `CONTRIBUTING.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::process;
use crate::shared::{self, Gate, array_header, basic_string, before_comment};

const MIN_KANJI_STEM_CHARACTERS: usize = 2;

/// The name this gate is invoked by.
const NAME: &str = "vocabulary";

/// The `vocabulary` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: NAME,
    purpose: concat!(
        "every Japanese term this repository writes is spelled as the specification ",
        "spells it, every coinage is declared with the address it stands for, and the ",
        "construct vocabulary is one vocabulary in all four layers that publish it"
    ),
    reference: "docs/vocabulary.toml",
    run,
};

/// The ledger, relative to the workspace root.
const LEDGER: &str = "docs/vocabulary.toml";

/// The derived glossary this gate holds the ledger against.
const GLOSSARY: &str = "spec/derived/terms.tsv";

/// The rule inventory a trace address must resolve in.
const RULES: &str = "spec/derived/rules.tsv";

/// The document skeleton, which numbers sections the inventory deliberately omits.
const ANCHORS: &str = "spec/derived/anchors.tsv";

/// The vendored rendering, read for the one question the glossary cannot answer: whether the specification ever writes a kanji skeleton on its own.
const SNAPSHOT: &str = "spec/snapshot/index.html";

/// The spell checker whose allowlist claims to hold only terms the specification chose.
const TYPOS: &str = "typos.toml";

/// A term of the specification's own glossary, written as the specification writes it.
const SPEC: &str = "spec";

/// A spelling this project coined, with the address it stands for.
const HOUSE: &str = "house";

/// An English word that sits one edit from a romanization without being a misspelling.
const ENGLISH: &str = "english";

/// The three tables the ledger can record, and no others.
const TABLES: [&str; 3] = [SPEC, HOUSE, ENGLISH];

/// What a `[[spec]]` entry carries.
const SPEC_KEYS: [&str; 2] = ["term", "anchor"];

/// What a `[[house]]` entry carries.
const HOUSE_KEYS: [&str; 3] = ["term", "rule", "why"];

/// What an `[[english]]` entry carries.
const ENGLISH_KEYS: [&str; 3] = ["term", "near", "why"];

/// Paths whose contents are somebody else's spelling, or this gate's own account of a spelling it rejects.
///
/// The vendored snapshot and its machine-written readings quote W3C and Unicode verbatim;
/// `DEVELOPMENT-HISTORY.md` is an archival log of what was written at the time, and correcting a word there would make the record false.
///
/// The last three are this gate, the derivation it reads, and the release notes.
/// A rejection notice has to be able to quote what it rejects: both modules document the defect they were written for by naming the misspelling, the truncated okurigana and the term each one stands for, and an entry saying which spelling was corrected has to name the one it replaced or it says nothing a reader can act on.
/// A scan that could not tell a defect from the record of one would leave the gate unable to explain itself.
/// `typos.toml` already excludes `CHANGELOG.md` for its own reasons; the rest of the exemption is narrow on purpose — it covers the two files a reviewer reading this gate is already reading, and nothing else.
const EXEMPT: [&str; 7] = [
    "spec/snapshot/",
    "spec/derived/",
    "spec/upstream/",
    "DEVELOPMENT-HISTORY.md",
    "CHANGELOG.md",
    "xtask/src/vocabulary.rs",
    "xtask/src/terms.rs",
];

/// The shortest romanization a near-miss is measured against.
///
/// Below six characters an edit of one is most of the word, and the comparison stops saying anything: `kabe` and `kana` are two terms, not a misspelling of one.
const NEAR_MISS_FLOOR: usize = 6;

/// The shortest token worth comparing at all.
const TOKEN_FLOOR: usize = 4;

fn passage_fields(row: &str) -> Option<(&str, &str)> {
    let (end, _) = row.match_indices('\t').nth(4)?;
    row.split_at_checked(end)
}

/// Return the authored fields after each exact five-field reference to the passage index.
fn authored_roles(index: &str, text: &str) -> String {
    let keys = index
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(passage_fields)
        .map(|(key, _)| key)
        .collect::<BTreeSet<_>>();
    text.lines()
        .map(|row| {
            passage_fields(row)
                .filter(|(key, _)| keys.contains(key))
                .map_or(row, |(_, rest)| rest)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Run every statement and report what does not hold.
fn run(_arguments: &[String]) -> io::Result<Vec<String>> {
    let root = shared::workspace_root()?;
    let glossary = glossary(&root)?;
    let ledger_text = fs::read_to_string(root.join(LEDGER))?;
    let (entries, mut violations) = parse(&ledger_text);

    let documents = tracked_files(&root)?;
    let mut corpus = Vec::new();
    for path in &documents {
        let name = shared::repository_path(path, &root)?;
        if EXEMPT.iter().any(|prefix| name.starts_with(prefix)) {
            continue;
        }
        match fs::read_to_string(path) {
            Ok(text) if name == crate::conform::passages::ROLES => {
                let index = fs::read_to_string(root.join(crate::inventory::PASSAGES.output))?;
                corpus.push((name, authored_roles(&index, &text)));
            },
            Ok(text) => corpus.push((name, text)),
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {},
            Err(error) => return Err(error),
        }
    }

    check_declarations(&glossary, &entries, &mut violations);
    check_use(&entries, &corpus, &mut violations);
    check_near_misses(&glossary, &entries, &corpus, &mut violations);
    violations.extend(check_respellings(&root, &glossary, &entries, &corpus)?);
    check_typos_allowlist(&root, &entries, &mut violations)?;
    check_construct_kinds(&root, &mut violations)?;
    check_trace_addresses(&root, &mut violations)?;

    println!(
        "{NAME}: examined {terms} glossary term(s) from {GLOSSARY}, {entries} ledger \
         entry/entries in {LEDGER}, and {files} tracked file(s)",
        terms = glossary.terms.len(),
        entries = entries.len(),
        files = corpus.len(),
    );
    Ok(violations)
}

/// One row of the derived glossary.
#[derive(Debug)]
struct Term {
    /// The anchor id, without the `term.` prefix.
    anchor: String,
    /// The English name.
    english: String,
    /// The Japanese.
    japanese: String,
    /// The romanization the document prints.
    romaji: String,
    /// That romanization, folded to ASCII.
    key: String,
    /// The folded words of a multi-word romanization.
    words: Vec<String>,
}

impl Term {
    /// Every spelling of this term an identifier in this workspace may carry.
    fn spellings(&self) -> BTreeSet<String> {
        let mut spellings = BTreeSet::new();
        spellings.insert(self.key.clone());
        spellings.insert(fold(&self.english));
        for word in &self.words {
            spellings.insert(word.clone());
        }
        for word in self.english.split([' ', '-']) {
            if word.len() >= TOKEN_FLOOR {
                spellings.insert(fold(word));
            }
        }
        spellings.remove("");
        spellings
    }
}

/// The derived glossary, indexed the two ways this gate reads it.
#[derive(Debug)]
struct Glossary {
    /// Every row, in document order.
    terms: Vec<Term>,
    /// The romanizations a near-miss is measured against: the `key` and `words` columns alone, never an English name.
    /// An English name is a word of the reader's own language, and measuring English morphology against it reports `readings` as a misspelling of `heading`.
    romanizations: BTreeSet<String>,
    /// Every spelling any term may legitimately be written as.
    allowed: BTreeSet<String>,
}

impl Glossary {
    /// The term a spelling belongs to, if any.
    fn term_of(&self, spelling: &str) -> Option<&Term> {
        self.terms
            .iter()
            .find(|term| term.spellings().contains(spelling))
    }
}

/// Read the derived glossary.
fn glossary(root: &Path) -> io::Result<Glossary> {
    let text = fs::read_to_string(root.join(GLOSSARY))?;
    let mut terms = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() || line.starts_with("anchor\t") {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [anchor, english, japanese, romaji, key, words, _] = fields.as_slice() else {
            return Err(io::Error::other(format!(
                "{GLOSSARY} has a row of {count} field(s); every row has seven",
                count = fields.len()
            )));
        };
        terms.push(Term {
            anchor: (*anchor).to_owned(),
            english: (*english).to_owned(),
            japanese: (*japanese).to_owned(),
            romaji: (*romaji).to_owned(),
            key: (*key).to_owned(),
            words: words
                .split_whitespace()
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>(),
        });
    }
    if terms.is_empty() {
        return Err(io::Error::other(format!(
            "{GLOSSARY} carries no terms; run `cargo run -p xtask -- derive`"
        )));
    }
    let mut romanizations = BTreeSet::new();
    let mut allowed = BTreeSet::new();
    for term in &terms {
        romanizations.insert(term.key.clone());
        for word in &term.words {
            romanizations.insert(word.clone());
        }
        allowed.extend(term.spellings());
    }
    romanizations.remove("");
    Ok(Glossary {
        terms,
        romanizations,
        allowed,
    })
}

/// One ledger entry.
#[derive(Debug)]
struct Entry {
    /// Which table it was written in.
    table: &'static str,
    /// The line its table header sits on.
    line: usize,
    /// The keys it carries.
    values: BTreeMap<String, String>,
}

impl Entry {
    /// The spelling this entry declares.
    fn term(&self) -> &str {
        self.values.get("term").map_or("", String::as_str)
    }
}

/// Read the ledger, reporting anything that is not the schema.
fn parse(text: &str) -> (Vec<Entry>, Vec<String>) {
    let mut entries: Vec<Entry> = Vec::new();
    let mut problems = Vec::new();
    let mut draft: Option<Entry> = None;

    for (line, raw) in (1_usize..).zip(text.lines()) {
        let content = before_comment(raw).trim();
        if content.is_empty() {
            continue;
        }
        if content.starts_with('[') {
            close(draft.take(), &mut entries, &mut problems);
            draft = TABLES
                .into_iter()
                .find(|table| array_header(content) == Some(table))
                .map(|table| Entry {
                    table,
                    line,
                    values: BTreeMap::new(),
                });
            if draft.is_none() {
                problems.push(format!(
                    "{LEDGER}:{line}: `{content}` is not a table this file has; the schema \
                     is `[[{SPEC}]]`, `[[{HOUSE}]]`, `[[{ENGLISH}]]` and nothing else"
                ));
            }
            continue;
        }
        let Some((key, rest)) = content.split_once('=') else {
            problems.push(format!(
                "{LEDGER}:{line}: `{content}` is neither a table header nor a `key = \
                 \"value\"` line"
            ));
            continue;
        };
        let key = key.trim().to_owned();
        let Some(draft) = draft.as_mut() else {
            problems.push(format!(
                "{LEDGER}:{line}: `{key}` sits outside a recognized table"
            ));
            continue;
        };
        let Some(value) = basic_string(rest.trim()) else {
            problems.push(format!(
                "{LEDGER}:{line}: `{key}` is not a double-quoted basic string"
            ));
            continue;
        };
        if draft.values.insert(key.clone(), value.to_owned()).is_some() {
            problems.push(format!("{LEDGER}:{line}: `{key}` is written twice"));
        }
    }
    close(draft.take(), &mut entries, &mut problems);
    (entries, problems)
}

/// Close a table, checking that it carries exactly the keys its kind requires.
fn close(draft: Option<Entry>, entries: &mut Vec<Entry>, problems: &mut Vec<String>) {
    let Some(entry) = draft else {
        return;
    };
    let required: &[&str] = match entry.table {
        SPEC => &SPEC_KEYS,
        HOUSE => &HOUSE_KEYS,
        _ => &ENGLISH_KEYS,
    };
    for key in required {
        if !entry.values.contains_key(*key) {
            problems.push(format!(
                "{LEDGER}:{line}: the `[[{table}]]` entry has no `{key}`",
                line = entry.line,
                table = entry.table
            ));
        }
    }
    for key in entry.values.keys() {
        if !required.contains(&key.as_str()) {
            problems.push(format!(
                "{LEDGER}:{line}: `{key}` is not a key a `[[{table}]]` entry carries",
                line = entry.line,
                table = entry.table
            ));
        }
    }
    if entries
        .iter()
        .any(|seen| seen.term() == entry.term() && !entry.term().is_empty())
    {
        problems.push(format!(
            "{LEDGER}:{line}: `{term}` is declared twice",
            line = entry.line,
            term = entry.term()
        ));
    }
    entries.push(entry);
}

/// Every `[[spec]]` entry names a glossary term and spells it the way that term is spelled.
fn check_declarations(glossary: &Glossary, entries: &[Entry], violations: &mut Vec<String>) {
    for entry in entries.iter().filter(|entry| entry.table == SPEC) {
        let term = entry.term();
        let anchor = entry.values.get("anchor").map_or("", String::as_str);
        let Some(found) = glossary
            .terms
            .iter()
            .find(|candidate| candidate.anchor == anchor)
        else {
            violations.push(format!(
                "{LEDGER}:{line}: `{term}` names `term.{anchor}`, which Appendix G does not \
                 define; {GLOSSARY} is the list of anchors there are",
                line = entry.line
            ));
            continue;
        };
        let folded = fold(term);
        if !found.spellings().contains(&folded) {
            violations.push(format!(
                "{LEDGER}:{line}: `{term}` is declared as `term.{anchor}`, but Appendix G \
                 writes that term `{english}` / {japanese} / `{romaji}`. The spellings this \
                 workspace may use for it are {spellings:?}",
                line = entry.line,
                english = found.english,
                japanese = found.japanese,
                romaji = found.romaji,
                spellings = found.spellings().into_iter().collect::<Vec<_>>(),
            ));
        }
    }
}

/// Every declared spelling is one the repository actually writes.
fn check_use(entries: &[Entry], corpus: &[(String, String)], violations: &mut Vec<String>) {
    for entry in entries {
        let term = entry.term();
        if term.is_empty() {
            continue;
        }
        let needle = term.to_lowercase();
        let used = corpus
            .iter()
            .any(|(name, text)| name != LEDGER && text.to_lowercase().contains(needle.as_str()));
        if !used {
            violations.push(format!(
                "{LEDGER}:{line}: nothing outside this ledger writes `{term}`. A declaration \
                 naming a spelling the repository has stopped using is a claim the present \
                 has already answered; deleting it is the reviewable act",
                line = entry.line
            ));
        }
    }
}

/// Nothing in the repository writes a token one edit from a romanization.
fn check_near_misses(
    glossary: &Glossary,
    entries: &[Entry],
    corpus: &[(String, String)],
    violations: &mut Vec<String>,
) {
    let mut declared: BTreeSet<String> = glossary.allowed.clone();
    for entry in entries {
        declared.insert(fold(entry.term()));
    }

    let mut found: BTreeMap<String, (String, BTreeSet<String>, usize)> = BTreeMap::new();
    for (name, text) in corpus {
        for token in tokens(text) {
            if declared.contains(&token) {
                continue;
            }
            let Some(near) = glossary.romanizations.iter().find(|romanization| {
                romanization.len() >= NEAR_MISS_FLOOR && one_edit(&token, romanization)
            }) else {
                continue;
            };
            let seen = found
                .entry(token)
                .or_insert_with(|| (near.clone(), BTreeSet::new(), 0));
            seen.1.insert(name.clone());
            seen.2 = seen.1.len();
        }
    }

    for (token, (near, files, count)) in found {
        let term = glossary.term_of(&near);
        let attribution = term.map_or_else(
            || format!("`{near}`"),
            |term| {
                format!(
                    "`{near}` (term.{anchor}, {japanese}, `{romaji}`)",
                    anchor = term.anchor,
                    japanese = term.japanese,
                    romaji = term.romaji,
                )
            },
        );
        let _ = count;
        violations.push(format!(
            "`{token}` is written in {span} file(s) and is one edit from {attribution}. If \
             it is that term, spell it the way Appendix G does; if it is a coinage, declare \
             it as `[[{HOUSE}]]`; if it is ordinary English, declare it as `[[{ENGLISH}]]`. \
             First file: {first}",
            span = files.len(),
            first = files.iter().next().map_or("?", String::as_str),
        ));
    }
}

/// Nothing in the repository respells a Japanese term the specification writes with kana.
fn check_respellings(
    root: &Path,
    glossary: &Glossary,
    entries: &[Entry],
    corpus: &[(String, String)],
) -> io::Result<Vec<String>> {
    let mut violations = Vec::new();
    let snapshot = fs::read_to_string(root.join(SNAPSHOT))?;
    let declared: BTreeSet<&str> = entries.iter().map(Entry::term).collect();

    for term in &glossary.terms {
        let skeleton = without_kana(&term.japanese);
        if skeleton.chars().count() < MIN_KANJI_STEM_CHARACTERS || skeleton == term.japanese {
            continue;
        }
        if declared.contains(skeleton.as_str()) {
            continue;
        }

        if mask(&snapshot, &term.japanese).contains(&skeleton) {
            continue;
        }
        let mut count = 0_usize;
        let mut files = BTreeSet::new();
        for (name, text) in corpus {
            let occurrences = mask(text, &term.japanese).matches(&skeleton).count();
            if occurrences > 0 {
                count = count
                    .checked_add(occurrences)
                    .ok_or_else(|| io::Error::other("too many term occurrences"))?;
                files.insert(name.clone());
            }
        }
        if count > 0 {
            violations.push(format!(
                "{skeleton} is written {count} time(s) in {span} file(s); the specification \
                 always writes {japanese} (term.{anchor}) and never {skeleton} on its own. \
                 First file: {first}",
                span = files.len(),
                japanese = term.japanese,
                anchor = term.anchor,
                first = files.iter().next().map_or("?", String::as_str),
            ));
        }
    }
    Ok(violations)
}

/// Every word `typos.toml` allows is one this ledger declares.
///
/// That file says of its own allowlist that "every entry is a term the specification chose,
/// not a word this project misspelled".
/// It was a sentence with no reader; this makes it one.
fn check_typos_allowlist(
    root: &Path,
    entries: &[Entry],
    violations: &mut Vec<String>,
) -> io::Result<()> {
    let text = fs::read_to_string(root.join(TYPOS))?;
    let declared: BTreeSet<String> = entries.iter().map(|entry| fold(entry.term())).collect();
    let mut inside = false;
    for (line, raw) in (1_usize..).zip(text.lines()) {
        let content = before_comment(raw).trim();
        if content.starts_with('[') {
            inside = content == "[default.extend-words]";
            continue;
        }
        if !inside || content.is_empty() {
            continue;
        }
        let Some((word, _)) = content.split_once('=') else {
            continue;
        };
        let word = word.trim();

        if !word.chars().all(|character| character.is_ascii_lowercase()) {
            continue;
        }
        if !declared.contains(&fold(word)) {
            violations.push(format!(
                "{TYPOS}:{line}: `{word}` is allowed by the spell checker but declared \
                 nowhere in {LEDGER}. That file states that every entry is a term the \
                 specification chose; the ledger is where that is said in a form a gate can \
                 read"
            ));
        }
    }
    Ok(())
}

/// The four surfaces that publish a construct's name publish the same names.
fn check_construct_kinds(root: &Path, violations: &mut Vec<String>) -> io::Result<()> {
    let surfaces = [
        (
            "jlreq_core::Construct::kind",
            construct_kinds_of_core(&fs::read_to_string(
                root.join("crates/jlreq-core/src/construct.rs"),
            )?),
        ),
        (
            "crates/jlreq-conformance/protocol.schema.json",
            construct_kinds_of_schema(&fs::read_to_string(
                root.join("crates/jlreq-conformance/protocol.schema.json"),
            )?)?,
        ),
        (
            "xtask/src/conform.rs",
            construct_kinds_of_conform(&fs::read_to_string(root.join("xtask/src/conform.rs"))?)?,
        ),
    ];

    let Some((first_name, first)) = surfaces.first() else {
        return Ok(());
    };
    if first.is_empty() {
        violations.push(format!(
            "no construct kind could be read from {first_name}; this check cannot state that \
             the four surfaces agree and therefore does not"
        ));
        return Ok(());
    }
    for (name, kinds) in surfaces.iter().skip(1) {
        if kinds.is_empty() {
            violations.push(format!(
                "no construct kind could be read from {name}; this check cannot state that \
                 the surfaces agree and therefore does not"
            ));
            continue;
        }
        let missing: Vec<&String> = first.difference(kinds).collect();
        let extra: Vec<&String> = kinds.difference(first).collect();
        if !missing.is_empty() || !extra.is_empty() {
            violations.push(format!(
                "the construct vocabulary of {name} is not the vocabulary of {first_name}: \
                 {first_name} has {missing:?} that {name} does not, and {name} has \
                 {extra:?} that {first_name} does not. One construct has one name"
            ));
        }
    }
    Ok(())
}

/// The kinds the core's frozen projection returns.
fn construct_kinds_of_core(source: &str) -> BTreeSet<String> {
    let mut kinds = BTreeSet::new();
    let mut inside = false;
    for line in source.lines() {
        if line.contains("pub const fn kind(") {
            inside = true;
            continue;
        }
        if inside {
            if line.trim() == "}" {
                inside = false;
                continue;
            }
            if let Some(rest) = line.split_once("=> \"")
                && let Some((kind, _)) = rest.1.split_once('"')
            {
                kinds.insert(kind.to_owned());
            }
        }
    }
    kinds
}

/// The kinds the published schema names for a construct.
///
/// The schema splits constructs across a `oneOf`, so a kind reaches a reader as a `const` on a branch of one shape and as an `enum` on a branch that groups several.
/// Both are read,
/// because a vocabulary that is only half-collected would report agreement it never checked.
fn construct_kinds_of_schema(source: &str) -> io::Result<BTreeSet<String>> {
    use crate::conform::Json;

    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "expected a construct kind in every schema branch",
        )
    };
    let schema = Json::parse(source).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid protocol schema: {error:?}"),
        )
    })?;
    let branches = schema
        .get("$defs")
        .and_then(|defs| defs.get("construct"))
        .and_then(|construct| construct.get("oneOf"))
        .and_then(Json::as_array)
        .ok_or_else(invalid)?;
    let mut kinds = BTreeSet::new();
    for branch in branches {
        let kind = branch
            .get("properties")
            .and_then(|fields| fields.get("kind"))
            .ok_or_else(invalid)?;
        match (kind.get("const"), kind.get("enum")) {
            (Some(value), None) => {
                kinds.insert(value.as_text().ok_or_else(invalid)?.to_owned());
            },
            (None, Some(values)) => {
                let names = values
                    .as_array()
                    .filter(|names| !names.is_empty())
                    .ok_or_else(invalid)?;
                for name in names {
                    kinds.insert(name.as_text().ok_or_else(invalid)?.to_owned());
                }
            },
            _ => return Err(invalid()),
        }
    }
    Ok(kinds)
}

/// The kinds the conformance reader's own list carries.
fn construct_kinds_of_conform(source: &str) -> io::Result<BTreeSet<String>> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "expected a string array in CONSTRUCT_KINDS",
        )
    };
    let syntax = crate::syntax::parse_file(source).map_err(io::Error::other)?;
    let declared = syntax
        .items
        .iter()
        .find_map(|item| {
            let syn::Item::Const(item) = item else {
                return None;
            };
            (item.ident == "CONSTRUCT_KINDS").then_some(item)
        })
        .ok_or_else(invalid)?;
    let syn::Expr::Reference(reference) = declared.expr.as_ref() else {
        return Err(invalid());
    };
    let syn::Expr::Array(items) = reference.expr.as_ref() else {
        return Err(invalid());
    };
    items
        .elems
        .iter()
        .map(|item| {
            let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(name),
                ..
            }) = item
            else {
                return Err(invalid());
            };
            Ok(name.value())
        })
        .collect()
}

/// Every rule address the trace emits resolves in the inventory.
fn check_trace_addresses(root: &Path, violations: &mut Vec<String>) -> io::Result<()> {
    let inventory = fs::read_to_string(root.join(RULES))?;
    let skeleton = fs::read_to_string(root.join(ANCHORS))?;
    let known: BTreeSet<&str> = inventory
        .lines()
        .chain(skeleton.lines())
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .filter_map(|line| line.split('\t').next())
        .filter(|address| *address != "address")
        .collect();

    let relative = "crates/jlreq-core/src/generated/rule_address.rs";
    let source = fs::read_to_string(root.join(relative))?;
    for (number, line) in (1_usize..).zip(source.lines()) {
        let line = line.trim();
        let address = line
            .strip_prefix("address: \"")
            .and_then(|rest| rest.split_once('"').map(|(address, _)| address))
            .or_else(|| {
                line.split_once("TableAddress(\"")
                    .and_then(|(_, rest)| rest.split_once('"').map(|(address, _)| address))
            });
        if address.is_some_and(|address| !known.contains(address)) {
            violations.push(format!(
                "{relative}:{number}: the generated trace address does not resolve in {RULES} or {ANCHORS}"
            ));
        }
    }
    Ok(())
}

/// Every lowercase word-part of a text, at or above the token floor.
///
/// A macron vowel is folded into the word rather than ending it.
/// Without that, prose glossing a term — "割注 is `warichū`" — hands the scanner the word with its last letter cut off, which is one edit from the romanization and would be reported as a misspelling of the very word it is quoting.
fn tokens(text: &str) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    let mut current = String::new();
    for character in text.chars() {
        if let Some(folded) = macron(character) {
            current.push(folded);
        } else if character.is_ascii_alphabetic() {
            current.push(character.to_ascii_lowercase());
        } else if current.len() >= TOKEN_FLOOR {
            tokens.insert(core::mem::take(&mut current));
        } else {
            current.clear();
        }
    }
    if current.len() >= TOKEN_FLOOR {
        tokens.insert(current);
    }
    tokens
}

/// The bare vowel a macron vowel stands for, or `None` for anything else.
const fn macron(character: char) -> Option<char> {
    match character {
        'ā' | 'Ā' => Some('a'),
        'ē' | 'Ē' => Some('e'),
        'ī' | 'Ī' => Some('i'),
        'ō' | 'Ō' => Some('o'),
        'ū' | 'Ū' => Some('u'),
        _ => None,
    }
}

/// A romanization folded to the ASCII an identifier can be spelled in.
///
/// The same fold `xtask/src/terms.rs` writes into the derived table, repeated here rather than shared because the two run on opposite sides of a generated file: this one must keep working if the table is stale, and would say nothing if it borrowed the table's own definition of agreement.
fn fold(text: &str) -> String {
    text.chars()
        .filter_map(|character| match character {
            ' ' | '-' | '_' | '\'' | '\u{2019}' => None,
            _ => Some(macron(character).unwrap_or_else(|| character.to_ascii_lowercase())),
        })
        .collect()
}

/// Whether two spellings differ by exactly one insertion, deletion or substitution.
fn one_edit(left: &str, right: &str) -> bool {
    if left == right {
        return false;
    }
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let (short, long) = if left.len() <= right.len() {
        (&left, &right)
    } else {
        (&right, &left)
    };
    if long.len().abs_diff(short.len()) > 1 {
        return false;
    }
    if short.len() == long.len() {
        return short
            .iter()
            .zip(long.iter())
            .filter(|(one, other)| one != other)
            .count()
            == 1;
    }
    let mut expected = short.iter().peekable();
    let mut skipped = false;
    for character in long {
        if expected.next_if(|c| *c == character).is_none() {
            if skipped {
                return false;
            }
            skipped = true;
        }
    }
    true
}

/// A Japanese string with every kana removed.
fn without_kana(text: &str) -> String {
    text.chars()
        .filter(|character| !is_kana(*character))
        .collect()
}

/// Whether a character is hiragana, katakana, or the katakana prolonged sound mark.
const fn is_kana(character: char) -> bool {
    matches!(character, '\u{3041}'..='\u{309f}' | '\u{30a0}'..='\u{30ff}')
}

/// A text with every occurrence of one needle replaced by spaces of the same length.
fn mask(text: &str, needle: &str) -> String {
    if needle.is_empty() {
        return text.to_owned();
    }
    text.replace(needle, &" ".repeat(needle.chars().count()))
}

/// Every file the index knows about, as absolute paths.
fn tracked_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = process::tracked_paths(root, &[])?
        .into_iter()
        .map(|path| root.join(path))
        .collect::<Vec<_>>();
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::{
        Entry, Glossary, Term, check_declarations, check_near_misses, check_respellings, check_use,
        fold, glossary, one_edit, parse, tokens, without_kana,
    };
    use crate::shared;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn the_vocabulary_check_includes_every_fuzz_target_and_input() {
        let excluded = super::EXEMPT
            .into_iter()
            .filter(|prefix| prefix.starts_with("fuzz/"))
            .collect::<Vec<_>>();
        assert_eq!(excluded, Vec::<&str>::new());
    }

    #[test]
    fn construct_names_come_from_the_schema_branch_even_after_wide_text() {
        let schema = r#"{"$defs":{"construct":{"oneOf":[
          {"properties":{"kind": {"description":"@","const":"ruby"},"extra":{"enum":["other"]}}},
          {"properties":{"kind":{"enum":["formula","warichu"]}}}
        ]}}}"#
            .replace('@', &"組".repeat(200));
        assert_eq!(
            super::construct_kinds_of_schema(&schema).expect("the schema declares two branches"),
            BTreeSet::from([
                "ruby".to_owned(),
                "formula".to_owned(),
                "warichu".to_owned()
            ])
        );
    }

    #[test]
    fn conform_names_come_from_the_array_initializer() {
        let program = r#"
            const DECOY: &str = "CONSTRUCT_KINDS = &[wrong]";
            const CONSTRUCT_KINDS: &[&str] =
                &["ruby", "warichu"];
        "#;
        assert_eq!(
            super::construct_kinds_of_conform(program).expect("the constant has a string array"),
            BTreeSet::from(["ruby".to_owned(), "warichu".to_owned()])
        );
    }

    /// A glossary of one term, built by hand so a check has exactly one thing to find.
    fn one(anchor: &str, english: &str, japanese: &str, romaji: &str) -> Glossary {
        let term = Term {
            anchor: anchor.to_owned(),
            english: english.to_owned(),
            japanese: japanese.to_owned(),
            romaji: romaji.to_owned(),
            key: fold(romaji),
            words: romaji
                .split([' ', '-'])
                .filter(|word| !word.is_empty())
                .map(fold)
                .collect(),
        };
        let mut romanizations = BTreeSet::new();
        romanizations.insert(term.key.clone());
        for word in &term.words {
            romanizations.insert(word.clone());
        }
        let allowed = term.spellings();
        Glossary {
            terms: vec![term],
            romanizations,
            allowed,
        }
    }

    fn entry(table: &'static str, values: &[(&str, &str)]) -> Entry {
        Entry {
            table,
            line: 1,
            values: values
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect::<BTreeMap<_, _>>(),
        }
    }

    #[test]
    fn a_macron_vowel_folds_to_its_bare_vowel_and_separators_disappear() {
        assert_eq!(fold("warichū"), "warichu");
        assert_eq!(fold("tate chū yoko"), "tatechuyoko");
        assert_eq!(fold("gyōdori"), "gyodori");
        assert_eq!(fold("tate-chu-yoko"), "tatechuyoko");
        assert_eq!(fold("tate_chu_yoko"), "tatechuyoko");

        assert_ne!(fold("furawake"), fold("furiwake"));
    }

    #[test]
    fn one_edit_is_one_insertion_deletion_or_substitution_and_never_none() {
        assert!(one_edit("furawake", "furiwake"));
        assert!(one_edit("warich", "warichu"));
        assert!(one_edit("warichuu", "warichu"));
        assert!(!one_edit("warichu", "warichu"));
        assert!(!one_edit("jidori", "gyodori"));
        assert!(!one_edit("abc", "abcde"));
    }

    #[test]
    fn a_macron_does_not_split_a_token() {
        let found = tokens("割注 is `warichū` in the glossary");
        assert!(found.contains("warichu"), "{found:?}");
        assert!(!found.contains("warich"), "{found:?}");
    }

    #[test]
    fn kana_are_removed_and_kanji_are_kept() {
        assert_eq!(without_kana("振分け"), "振分");
        assert_eq!(without_kana("添え字"), "添字");
        assert_eq!(without_kana("字取り"), "字取");
        assert_eq!(without_kana("割注"), "割注");
    }

    #[test]
    fn a_declaration_claiming_a_spelling_the_glossary_lacks_is_reported() {
        let glossary = one("furiwake", "furiwake", "振分け", "furiwake");
        let mut violations = Vec::new();
        check_declarations(
            &glossary,
            &[entry(
                "spec",
                &[("term", "furawake"), ("anchor", "furiwake")],
            )],
            &mut violations,
        );
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("furawake"), "{violations:?}");
        assert!(violations[0].contains("振分け"), "{violations:?}");

        let mut held = Vec::new();
        check_declarations(
            &glossary,
            &[entry(
                "spec",
                &[("term", "furiwake"), ("anchor", "furiwake")],
            )],
            &mut held,
        );
        assert!(held.is_empty(), "{held:?}");
    }

    #[test]
    fn a_declaration_naming_no_anchor_of_the_glossary_is_reported() {
        let glossary = one("furiwake", "furiwake", "振分け", "furiwake");
        let mut violations = Vec::new();
        check_declarations(
            &glossary,
            &[entry(
                "spec",
                &[("term", "furiwake"), ("anchor", "nothing")],
            )],
            &mut violations,
        );
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("term.nothing"), "{violations:?}");
    }

    #[test]
    fn a_declaration_nothing_writes_expires_by_itself() {
        let corpus = [("README.md".to_owned(), "nothing here".to_owned())];
        let mut violations = Vec::new();
        check_use(
            &[entry(
                "house",
                &[("term", "tcy"), ("rule", "3.2.5"), ("why", "…")],
            )],
            &corpus,
            &mut violations,
        );
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("tcy"), "{violations:?}");

        let used = [("README.md".to_owned(), "the tcy.group event".to_owned())];
        let mut held = Vec::new();
        check_use(
            &[entry(
                "house",
                &[("term", "tcy"), ("rule", "3.2.5"), ("why", "…")],
            )],
            &used,
            &mut held,
        );
        assert!(held.is_empty(), "{held:?}");
    }

    #[test]
    fn references_to_the_published_heading_anchors_keep_their_spelling() -> std::io::Result<()> {
        let violations = super::run(&[])?;
        if violations.iter().any(|error| error.contains("gyoudori")) {
            return Err(std::io::Error::other(format!("{violations:?}")));
        }
        Ok(())
    }

    #[test]
    fn a_stale_reference_or_an_authored_word_stays_in_the_corpus() {
        let key = "4.1.6\tparagraph\tprocessing_of_gyoudori\t7532\t7533";
        let index = format!("{key}\t7532\t7533\t-");
        let row = format!("{key}\t-\t-\tdefinition@210\tdefinition@78");
        let quoted = super::authored_roles(&index, &row);
        assert!(!tokens(&quoted).contains("gyoudori"));
        for text in [
            row.replace("7533", "7535"),
            row.replace("4.1.6", "4.1.7"),
            row.replace("paragraph", "item"),
            row.replace("gyoudori", "gyoudori_extra"),
            row.replace("definition", "gyoudori"),
            "# gyoudori".to_owned(),
        ] {
            let authored = super::authored_roles(&index, &text);
            assert!(tokens(&authored).contains("gyoudori"), "{text}");
        }
    }

    #[test]
    fn a_near_miss_is_reported_and_a_declaration_settles_it() {
        let glossary = one("furiwake", "furiwake", "振分け", "furiwake");
        let corpus = [(
            "crates/jlreq/src/document.rs".to_owned(),
            "pub fn furawake(&mut self)".to_owned(),
        )];
        let mut violations = Vec::new();
        check_near_misses(&glossary, &[], &corpus, &mut violations);
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("furawake"), "{violations:?}");
        assert!(violations[0].contains("term.furiwake"), "{violations:?}");

        let mut settled = Vec::new();
        check_near_misses(
            &glossary,
            &[entry(
                "english",
                &[("term", "furawake"), ("near", "furiwake"), ("why", "…")],
            )],
            &corpus,
            &mut settled,
        );
        assert!(settled.is_empty(), "{settled:?}");
    }

    #[test]
    fn a_term_spelled_the_specifications_way_is_not_a_near_miss() {
        let glossary = one("furiwake", "furiwake", "振分け", "furiwake");
        let corpus = [(
            "crates/jlreq/src/document.rs".to_owned(),
            "pub fn furiwake(&mut self)".to_owned(),
        )];
        let mut violations = Vec::new();
        check_near_misses(&glossary, &[], &corpus, &mut violations);
        assert!(violations.is_empty(), "{violations:?}");
    }

    #[test]
    fn a_truncated_okurigana_is_reported_only_where_the_specification_never_writes_it_bare() {
        let root = shared::workspace_root().expect("the workspace root is locatable");

        let respelled = one(
            "ornament-characters",
            "ornament characters",
            "添え字",
            "soeji",
        );
        let corpus = [("README.md".to_owned(), "| 添字 | `script` |".to_owned())];
        let violations =
            check_respellings(&root, &respelled, &[], &corpus).expect("the snapshot is readable");
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("添字"), "{violations:?}");

        let correct = [("README.md".to_owned(), "| 添え字 | `script` |".to_owned())];
        let held =
            check_respellings(&root, &respelled, &[], &correct).expect("the snapshot is readable");
        assert!(held.is_empty(), "{held:?}");
    }

    #[test]
    fn a_skeleton_the_specification_writes_bare_is_not_a_respelling() {
        let root = shared::workspace_root().expect("the workspace root is locatable");

        let alignment = one(
            "line-end-alignment",
            "line-end alignment",
            "行末そろえ",
            "gyōmatsu soroe",
        );
        let corpus = [(
            "docs/design/geometry.md".to_owned(),
            "行末の空き".to_owned(),
        )];
        let violations =
            check_respellings(&root, &alignment, &[], &corpus).expect("the snapshot is readable");
        assert!(violations.is_empty(), "{violations:?}");
    }

    #[test]
    fn the_ledger_reader_reports_everything_that_is_not_the_schema() {
        let (entries, problems) = parse(
            "[[spec]]\nterm = \"warichu\"\nanchor = \"warichu\"\n\
             [[nonsense]]\nterm = \"x\"\n\
             [[house]]\nterm = \"tcy\"\n\
             [[english]]\nterm = \"chosen\"\nnear = \"chosei\"\nwhy = \"…\"\nextra = \"no\"\n",
        );
        assert_eq!(entries.len(), 3, "{entries:?}");
        let joined = problems.join("\n");
        assert!(joined.contains("nonsense"), "{joined}");
        assert!(joined.contains("`rule`"), "{joined}");
        assert!(joined.contains("`why`"), "{joined}");
        assert!(joined.contains("`extra`"), "{joined}");
    }

    #[test]
    fn a_term_declared_twice_is_reported() {
        let (_, problems) = parse(
            "[[spec]]\nterm = \"warichu\"\nanchor = \"warichu\"\n\
             [[spec]]\nterm = \"warichu\"\nanchor = \"warichu\"\n",
        );
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("declared twice")),
            "{problems:?}"
        );
    }

    #[test]
    fn the_derived_glossary_carries_the_terms_this_workspace_depends_on() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        let glossary = glossary(&root).expect("spec/derived/terms.tsv is readable");
        for (anchor, japanese, spelling) in [
            ("furiwake", "振分け", "furiwake"),
            ("warichu", "割注", "warichu"),
            ("jidori", "字取り", "jidori"),
            ("tate-chu-yoko", "縦中横", "tatechuyoko"),
            ("ornament-characters", "添え字", "soeji"),
        ] {
            let term = glossary
                .terms
                .iter()
                .find(|term| term.anchor == anchor)
                .unwrap_or_else(|| panic!("Appendix G defines term.{anchor}"));
            assert_eq!(term.japanese, japanese, "term.{anchor}");
            assert!(
                term.spellings().contains(spelling),
                "term.{anchor} spells itself {:?}",
                term.spellings()
            );
        }
    }
}
