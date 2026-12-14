// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rejects stale derived facts, duplicated generated tables and unresolved design paths.
//!
//! Counts and engine locales come from their machine-readable carriers.
//! Markdown and data files are prose throughout; source files contribute comments only.
//! Historical records and copied upstream text are excluded.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use crate::engines::{self, Locale, Manifest};
use crate::process;
use crate::repository;
use crate::shared::{self, Gate};

const DECIMAL_RADIX: usize = 10;
const HUNDRED: usize = 100;
const MAX_SPELLED_COUNT: usize = 999;
const ESCAPE_CHARACTERS: usize = 2;
const COMMENT_DELIMITER_CHARACTERS: usize = 2;
const MIN_ESCAPE_CLOSING_QUOTE_OFFSET: usize = 3;
const MAX_ESCAPE_CLOSING_QUOTE_OFFSET: usize = 6;
const SIMPLE_CHARACTER_CLOSING_QUOTE_OFFSET: usize = 2;
const SIMPLE_CHARACTER_LITERAL_CHARACTERS: usize = 3;
const ADR_NUMBER_DIGITS: usize = 4;

/// The published suite, whose cases are the one record of how many there are, and which the reference engines' milestone files partition.
pub(crate) const PROTOCOL_SUITE: &str = "crates/jlreq-conformance/suite.ndjson";

/// The derived inventory of the places JLReq permits more than one reading.
const POLICY_QUESTIONS: &str = "spec/derived/questions.tsv";

/// The derived inventory of the rules JLReq states.
const RULE_INVENTORY: &str = "spec/derived/rules.tsv";

/// The ledger that classifies every inventoried rule the suite does not name.
const RULE_LEDGER: &str = "docs/conformance-deferrals.toml";

/// The generated census summary, which is the one record of the census kinds and their counts.
pub(crate) const CENSUS_SUMMARY: &str = "docs/generated/conformance-summary.md";

/// This file, which writes out every phrase it goes looking for.
const THIS_FILE: &str = "xtask/src/facts.rs";

/// The archival records, which state what each entry was written with.
const ARCHIVAL: [&str; 2] = ["CHANGELOG.md", "DEVELOPMENT-HISTORY.md"];

/// The directories holding verbatim copies of text other authors wrote: the upstream snapshot and the license texts.
///
/// A sentence in one is its authors', and nothing this repository states.
const UPSTREAM: [&str; 2] = ["spec/snapshot/", "LICENSES/"];

/// The directories whose Markdown files name paths this gate holds to the tree.
const PATH_HOLDING: [&str; 2] = ["docs/adr/", "docs/design/"];

/// The header bullets that mark a path as deliberately absent from the tree.
///
/// `Not built` is a path a decision describes and nobody has written yet.
/// `Retired` is a path the decision was argued against, which a later one removed; renaming it would make the citation false.
const ABSENCE_MARKERS: [&str; 2] = ["- Not built:", "- Retired:"];

/// The `facts` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: "facts",
    purpose: concat!(
        "every derived figure or locale restated in prose matches its machine-readable carrier, ",
        "no document but docs/generated/engines.md holds ",
        "a milestone table or a table of spec/derived/, every census table is the census ",
        "summary, and every path an accepted ADR or design document names exists, is listed ",
        "under its header's Not built or Retired bullet, or is one git ignores"
    ),
    reference: "CONTRIBUTING.md",
    run,
};

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if let Some(first) = arguments.first() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the facts gate takes no arguments; got `{first}`"),
        ));
    }
    let root = shared::workspace_root()?;
    let tracked: Vec<String> = repository::tracked_files(&root)?
        .iter()
        .map(|file| shared::repository_path(file, &root))
        .collect::<io::Result<_>>()?;
    let inspection = inspect(
        &tracked,
        |relative| fs::read_to_string(root.join(relative)),
        |paths| ignored_paths(&root, paths),
    )?;
    println!(
        "facts: derived {facts} fact(s), and checked {templates} phrasing(s) in {markdown} \
         Markdown file(s), {data} data file(s) and the comments of {sources} source file(s); \
         read {tables} table(s) for a restated milestone or spec/derived/ table, and held \
         {census_tables} census table(s); resolved {named} backticked path(s) in {held} ADR and \
         design document(s)",
        facts = inspection.facts,
        templates = inspection.templates,
        markdown = inspection.markdown,
        data = inspection.data,
        sources = inspection.sources,
        tables = inspection.tables,
        census_tables = inspection.census_tables,
        named = inspection.paths.named,
        held = inspection.paths.documents,
    );
    Ok(inspection.paths.violations)
}

/// What the gate found in one checkout, and how much of it the gate read.
#[derive(Debug, Default)]
struct Inspection {
    /// How many facts were derived.
    facts: usize,
    /// How many derived-fact phrasings were checked.
    templates: usize,
    /// How many Markdown files were read for them.
    markdown: usize,
    /// How many data files were read whole for them.
    data: usize,
    /// How many source files' comments were read for them.
    sources: usize,
    /// How many Markdown tables were read for a restated milestone or `spec/derived/` table.
    tables: usize,
    /// How many census tables were held to the census summary.
    census_tables: usize,
    /// Every violation of all four checks, and what the path check read.
    paths: PathReport,
}

/// Run every check over one checkout.
///
/// `tracked` is every tracked path, `read` reads one of them, and `ignored` answers which of the paths it is given git ignores: the checkout's in the gate and a fixture's in a test.
/// A tracked file `read` cannot read as text is not prose, and is passed over.
fn inspect(
    tracked: &[String],
    mut read: impl FnMut(&str) -> io::Result<String>,
    ignored: impl FnOnce(&[String]) -> io::Result<BTreeSet<String>>,
) -> io::Result<Inspection> {
    let (facts, mut violations) = Facts::derive(tracked, &mut read)?;
    let templates = carriers(&facts);

    let mut documents = Vec::new();
    for relative in tracked {
        if relative == THIS_FILE
            || ARCHIVAL.contains(&relative.as_str())
            || UPSTREAM
                .iter()
                .any(|directory| relative.starts_with(directory))
        {
            continue;
        }
        let Ok(source) = read(relative) else {
            continue;
        };
        let (kind, text) = prose(relative, &source);
        documents.push(Document {
            relative: relative.clone(),
            kind,
            text,
        });
    }
    violations.extend(carrier_violations(&facts, &templates, &documents));

    let mut inspection = Inspection {
        facts: facts.values.len(),
        templates: templates.len(),
        ..Inspection::default()
    };
    let derived = derived_tables(tracked);
    for document in &documents {
        match document.kind {
            Kind::Markdown => inspection.markdown = inspection.markdown.saturating_add(1),
            Kind::Data => {
                inspection.data = inspection.data.saturating_add(1);
                continue;
            },
            Kind::Source => {
                inspection.sources = inspection.sources.saturating_add(1);
                continue;
            },
        }
        if document.relative != engines::GENERATED {
            let (table_count, problems) =
                restated_table_violations(&document.relative, &document.text, &derived);
            inspection.tables = inspection.tables.saturating_add(table_count);
            violations.extend(problems);
        }
        if document.relative != CENSUS_SUMMARY {
            let (found, problems) =
                census_table_violations(&document.relative, &document.text, &facts.census);
            inspection.census_tables = inspection.census_tables.saturating_add(found);
            violations.extend(problems);
        }
    }

    inspection.paths = held_path_violations(tracked, &mut read, ignored)?;
    violations.append(&mut inspection.paths.violations);
    inspection.paths.violations = violations;
    Ok(inspection)
}

/// Whether a path names a Markdown file.
fn is_markdown(relative: &str) -> bool {
    Path::new(relative)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
}

/// What a fact is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    /// A count.
    Count(u64),
    /// A transcription locale.
    Locale(Locale),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Judgment {
    NotClaim,
    Correct,
    Stale,
}

impl Value {
    /// The way a sentence would state this value, in this repository's own spelling.
    fn rendered(self) -> String {
        match self {
            Self::Count(count) => match usize::try_from(count) {
                Ok(small) => spelled(small).unwrap_or_else(|| count.to_string()),
                Err(_) => count.to_string(),
            },
            Self::Locale(locale) => locale.code().to_owned(),
        }
    }

    /// Whether `token` states this value, or `None` when it states no value of this kind.
    fn judge(self, token: &str) -> Judgment {
        match self {
            Self::Count(count) => {
                if is_digits(token) {
                    return match token.replace(',', "").parse::<u64>() {
                        Ok(n) => {
                            if n == count {
                                Judgment::Correct
                            } else {
                                Judgment::Stale
                            }
                        },
                        Err(_) => Judgment::NotClaim,
                    };
                }
                if is_number_word(token) {
                    return if Some(token.to_owned()) == self.spelled_count() {
                        Judgment::Correct
                    } else {
                        Judgment::Stale
                    };
                }
                Judgment::NotClaim
            },
            Self::Locale(locale) => Locale::read(token).map_or(Judgment::NotClaim, |read| {
                if read == locale {
                    Judgment::Correct
                } else {
                    Judgment::Stale
                }
            }),
        }
    }

    /// The house spelling of a count, if this is one.
    fn spelled_count(self) -> Option<String> {
        match self {
            Self::Count(count) => match usize::try_from(count) {
                Ok(small) => spelled(small),
                Err(_) => None,
            },
            Self::Locale(_) => None,
        }
    }
}

/// One fact, with what it is of and where it comes from.
#[derive(Debug, Clone)]
struct Fact {
    /// What the fact is, for a violation message.
    subject: String,
    /// The file the fact is derived from.
    source: String,
    /// The fact itself.
    value: Value,
}

/// Everything this gate derives from the tree.
#[derive(Debug, Default)]
struct Facts {
    /// Every fact a phrase may name, by the key its templates use.
    values: BTreeMap<String, Fact>,
    /// Every reference engine, by the name of its directory and the label a sentence names it by, in directory order.
    engines: Vec<(String, String)>,
    /// Each census kind's request count.
    census: BTreeMap<String, u64>,
}

#[derive(Clone, Copy)]
struct FactName<'a> {
    key: &'a str,
    subject: &'a str,
}

impl<'a> FactName<'a> {
    const fn new(key: &'a str, subject: &'a str) -> Self {
        Self { key, subject }
    }
}

impl Facts {
    /// The reference engine whose own directory holds `relative`, if any.
    fn engine_of(&self, relative: &str) -> Option<&str> {
        let rest = relative.strip_prefix("engines/")?;
        let (name, _) = rest.split_once('/')?;
        self.engines
            .iter()
            .map(|(engine, _)| engine.as_str())
            .find(|engine| *engine == name)
    }

    /// Record one fact.
    fn insert(&mut self, name: FactName<'_>, source: &str, value: Value) {
        let FactName { key, subject } = name;
        self.values.insert(
            key.to_owned(),
            Fact {
                subject: subject.to_owned(),
                source: source.to_owned(),
                value,
            },
        );
    }

    /// Derive every fact from the files that carry it.
    ///
    /// A fact that cannot be derived is a violation rather than an error, so that the rest of the gate still reports what it can.
    /// `read` reads one tracked file: the checkout's in the gate, a fixture's in a test.
    fn derive(
        tracked: &[String],
        mut read: impl FnMut(&str) -> io::Result<String>,
    ) -> io::Result<(Self, Vec<String>)> {
        let mut facts = Self::default();
        let mut problems = Vec::new();

        let suite = read(PROTOCOL_SUITE)?;
        let answered = count(suite_questions(&suite));
        facts.insert(
            FactName::new("answered", "policy questions the published suite answers"),
            PROTOCOL_SUITE,
            answered,
        );

        let questions = read(POLICY_QUESTIONS)?;
        let questions = count(tsv_rows(&questions));
        facts.insert(
            FactName::new("questions", "policy questions"),
            POLICY_QUESTIONS,
            questions,
        );

        let rules = read(RULE_INVENTORY)?;
        let rules = count(tsv_rows(&rules));
        facts.insert(
            FactName::new("rules", "inventoried rules"),
            RULE_INVENTORY,
            rules,
        );

        let ledger = ledger_tables(&read(RULE_LEDGER)?);
        let of = |table: &str| ledger.get(table).copied().unwrap_or(0);
        facts.insert(
            FactName::new("owned", "rules a published case covers"),
            RULE_LEDGER,
            count(of("owned")),
        );
        facts.insert(
            FactName::new("editorial", "rules classified editorial"),
            RULE_LEDGER,
            count(of("editorial")),
        );
        facts.insert(
            FactName::new("non-observable", "rules classified non-observable"),
            RULE_LEDGER,
            count(of("non-observable")),
        );
        facts.insert(
            FactName::new("classified", "rules classified editorial or non-observable"),
            RULE_LEDGER,
            count(of("editorial").saturating_add(of("non-observable"))),
        );

        let (census, total) = census_counts(&read(CENSUS_SUMMARY)?);
        if census.is_empty() {
            problems.push(format!(
                "{CENSUS_SUMMARY} tabulates no census; the census facts cannot be stated"
            ));
        }
        facts.insert(
            FactName::new("censuses", "census kinds"),
            CENSUS_SUMMARY,
            count(census.len()),
        );
        facts.insert(
            FactName::new("census-requests", "census requests"),
            CENSUS_SUMMARY,
            Value::Count(total),
        );
        facts.census = census;

        let sample = engines::SAMPLE;
        match sample.locale(&mut read)? {
            Ok(locale) => facts.insert(
                FactName::new(
                    "locale.rust",
                    &format!("the transcription the {} engine reads", sample.label),
                ),
                sample.files.first().copied().unwrap_or_default(),
                Value::Locale(locale),
            ),
            Err(problem) => problems.push(problem.to_string()),
        }
        let (manifests, unread) = engines::discover(tracked, &mut read)?;
        problems.extend(unread);
        for manifest in &manifests {
            facts.derive_engine(manifest, &mut read, &mut problems)?;
        }
        Ok((facts, problems))
    }

    /// Derive the transcription one reference engine's build selects.
    fn derive_engine(
        &mut self,
        manifest: &Manifest,
        mut read: impl FnMut(&str) -> io::Result<String>,
        problems: &mut Vec<String>,
    ) -> io::Result<()> {
        let name = &manifest.name;
        self.engines.push((name.clone(), manifest.label.clone()));
        match engines::site_locale(&manifest.reads_site, &read(&manifest.reads_site)?) {
            Ok(locale) => self.insert(
                FactName::new(
                    &format!("locale.{name}"),
                    &format!("the transcription the {} engine reads", manifest.label),
                ),
                &manifest.reads_site,
                Value::Locale(locale),
            ),
            Err(problem) => problems.push(problem.to_string()),
        }
        Ok(())
    }
}

/// A count as a fact value.
fn count(value: usize) -> Value {
    Value::Count(match u64::try_from(value) {
        Ok(count) => count,
        Err(_) => u64::MAX,
    })
}

/// How many policy questions the published suite states an answer to.
///
/// A case names them under its own `style` object, whose every scalar key is a question name except `profile`, which selects the answers the case does not state.
fn suite_questions(suite: &str) -> usize {
    let mut named = BTreeSet::new();
    for line in suite.lines() {
        let mut rest = line;
        while let Some(at) = rest.find("\"style\":{") {
            let body = rest
                .get(at.saturating_add("\"style\":".len())..)
                .unwrap_or("");
            let mut depth = 0_i32;
            let mut end = body.len();
            for (index, character) in body.char_indices() {
                match character {
                    '{' => depth = depth.saturating_add(1),
                    '}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            end = index;
                            break;
                        }
                    },
                    _ => {},
                }
            }
            for key in quoted_keys(body.get(..end).unwrap_or("")) {
                if key != "profile" {
                    named.insert(key);
                }
            }
            rest = body;
        }
    }
    named.len()
}

/// Every `"key":` of one flat JSON object, which is every question one case states.
fn quoted_keys(object: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = object;
    while let Some(at) = rest.find('"') {
        let tail = rest.get(at.saturating_add(1)..).unwrap_or("");
        let Some(close) = tail.find('"') else {
            break;
        };
        let key = tail.get(..close).unwrap_or("");
        let after = tail.get(close.saturating_add(1)..).unwrap_or("");
        if after.trim_start().starts_with(':') {
            keys.push(key.to_owned());
        }
        rest = after;
    }
    keys
}

/// How many records a derived table holds: every line that is not a comment, a blank or the header.
fn tsv_rows(source: &str) -> usize {
    source
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .count()
        .saturating_sub(1)
}

/// How many `[[table]]` entries of each name a TOML ledger holds.
fn ledger_tables(source: &str) -> BTreeMap<String, usize> {
    let mut tables: BTreeMap<String, usize> = BTreeMap::new();
    for line in source.lines() {
        if let Some(name) = shared::array_header(shared::before_comment(line).trim()) {
            let entry = tables.entry(name.to_owned()).or_default();
            *entry = entry.saturating_add(1);
        }
    }
    tables
}

/// Every census kind the summary tabulates, with its count, and the total.
fn census_counts(summary: &str) -> (BTreeMap<String, u64>, u64) {
    let mut counts = BTreeMap::new();
    let mut total = 0_u64;
    for table in markdown_tables(summary) {
        for (_, cells) in &table.rows {
            let (Some(name), Some(value)) = (cells.first(), cells.get(1)) else {
                continue;
            };
            let Some(value) = cell_number(value) else {
                continue;
            };
            if let Some(kind) = backticked(name) {
                counts.insert(kind.to_owned(), value);
            } else if name.trim_matches('*') == "Total" {
                total = value;
            }
        }
    }
    (counts, total)
}

/// How this repository spells a count.
///
/// The house style these documents already use — `twenty-three`, `hundred-and-nineteen`, no leading `one` before `hundred`.
/// Beyond nine hundred and ninety-nine there is no spelling and the caller is told so rather than given a wrong one.
pub(crate) fn spelled(value: usize) -> Option<String> {
    const UNITS: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = [
        "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    fn under_hundred(value: usize) -> Option<String> {
        if let Some(word) = UNITS.get(value) {
            return Some((*word).to_owned());
        }
        let ten = TENS.get(value.checked_div(DECIMAL_RADIX)?).copied()?;
        let unit = value.checked_rem(DECIMAL_RADIX)?;
        if unit == 0 {
            return Some(ten.to_owned());
        }
        Some(format!("{ten}-{unit}", unit = UNITS.get(unit).copied()?))
    }
    if value < HUNDRED {
        return under_hundred(value);
    }
    if value > MAX_SPELLED_COUNT {
        return None;
    }
    let hundreds = value.checked_div(HUNDRED)?;
    let head = if hundreds == 1 {
        "hundred".to_owned()
    } else {
        format!("{count}-hundred", count = UNITS.get(hundreds).copied()?)
    };
    let rest = value.checked_rem(HUNDRED)?;
    if rest == 0 {
        return Some(head);
    }
    Some(format!("{head}-and-{rest}", rest = under_hundred(rest)?))
}

/// Whether every hyphen-separated part of `token` is a word English counts with.
///
/// The spellings a document might write are not enumerable in advance, so a claim is recognized by the shape of the word in its slot rather than by matching a list of figures.
fn is_number_word(token: &str) -> bool {
    /// The words that carry a quantity.
    const COUNTS: [&str; 31] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
        "thirty",
        "forty",
        "fifty",
        "sixty",
        "seventy",
        "eighty",
        "ninety",
        "hundred",
        "thousand",
        "million",
    ];
    /// The word that joins two of them, which carries none on its own.
    const JOINER: &str = "and";
    !token.is_empty()
        && token
            .split('-')
            .all(|part| COUNTS.contains(&part) || part == JOINER)
        && token.split('-').any(|part| COUNTS.contains(&part))
}

/// Whether `token` is a count written in digits, grouped by commas or not.
fn is_digits(token: &str) -> bool {
    token.starts_with(|character: char| character.is_ascii_digit())
        && token.ends_with(|character: char| character.is_ascii_digit())
        && token
            .chars()
            .all(|character| character.is_ascii_digit() || character == ',')
}

/// One file read as a single lower-cased line, so a claim that wrapped is still one claim.
pub(crate) struct Flattened {
    /// The whole file, comment markers and emphasis removed and whitespace collapsed.
    pub(crate) text: String,
    /// The line each byte of `text` came from.
    lines: Vec<usize>,
}

impl Flattened {
    /// Which line of the original file the byte at `at` came from.
    fn line_at(&self, at: usize) -> usize {
        self.lines.get(at).copied().unwrap_or(0)
    }
}

/// Read a source file as one lower-cased line.
///
/// A sentence that states a figure is wrapped by the same rules as every other sentence, so the count and the words it qualifies are routinely on two lines, in a Markdown paragraph and behind `///`, `//!`, `//`, `;;`, `#` or `(**` alike.
/// Emphasis markers are dropped for the same reason: `**twenty-one** of the` is the claim.
pub(crate) fn flattened(source: &str) -> Flattened {
    let mut text = String::new();
    let mut lines = Vec::new();
    for (offset, line) in source.lines().enumerate() {
        let number = offset.saturating_add(1);
        let mut rest = line.trim_start();
        for marker in ["//!", "///", "//", ";;", "(**", "*)", "#"] {
            if let Some(stripped) = rest.strip_prefix(marker) {
                rest = stripped.trim_start();
                break;
            }
        }
        for character in rest.chars() {
            if character == '*' || character == '_' {
                continue;
            }
            if character.is_whitespace() {
                push_space(&mut text, &mut lines, number);
                continue;
            }
            for lowered in character.to_lowercase() {
                text.push(lowered);
                lines.extend(core::iter::repeat_n(number, lowered.len_utf8()));
            }
        }
        push_space(&mut text, &mut lines, number);
    }
    Flattened { text, lines }
}

/// Collapse a run of whitespace into the one space a flattened file holds.
fn push_space(text: &mut String, lines: &mut Vec<usize>, number: usize) {
    if !text.ends_with(' ') {
        text.push(' ');
        lines.push(number);
    }
}

/// A phrase as `flattened` would read it: lower-cased, emphasis dropped, whitespace collapsed.
fn normalized(phrase: &str) -> String {
    let mut normal = String::new();
    for character in phrase.chars() {
        if character == '*' || character == '_' {
            continue;
        }
        if character.is_whitespace() {
            if !normal.ends_with(' ') {
                normal.push(' ');
            }
            continue;
        }
        normal.extend(character.to_lowercase());
    }
    normal
}

/// One piece of a phrase template.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    /// Text the phrase states verbatim, normalized the way `flattened` reads a file.
    Literal(String),
    /// Where a fact goes, by the key the fact is stored under.
    Slot(String),
}

/// One phrasing of one or more facts.
///
/// Written as the sentence fragment with `{key}` where each fact goes, and `{{` and `}}` for a brace the fragment itself contains.
/// Every fragment is specific enough that a match is the claim and not another sentence about something else counted: `the {questions} policy questions` is this inventory, and a bare `{cases} cases` would be every pair and triple anyone counts.
#[derive(Debug, Clone)]
struct Template {
    /// The fragment as written, for a violation message.
    written: String,
    /// The fragment, split into what it states verbatim and where its facts go.
    pieces: Vec<Piece>,
}

impl Template {
    /// A phrasing to check when prose uses it.
    fn new(written: &str) -> Self {
        Self {
            written: written.to_owned(),
            pieces: pieces(written),
        }
    }

    /// Every key this phrasing names.
    fn keys(&self) -> impl Iterator<Item = &str> {
        self.pieces.iter().filter_map(|piece| match piece {
            Piece::Slot(key) => Some(key.as_str()),
            Piece::Literal(_) => None,
        })
    }

    /// Every place `text` writes this phrasing, with what it wrote in each slot.
    ///
    /// The search is anchored on the longest verbatim piece and reads outward from it, so a slot is read in the direction that leaves the pieces around it where they belong.
    fn matches<'t>(&'t self, text: &'t str) -> Vec<Vec<Filled<'t>>> {
        let anchor = self
            .pieces
            .iter()
            .enumerate()
            .filter_map(|(index, piece)| match piece {
                Piece::Literal(literal) => Some((index, literal.as_str())),
                Piece::Slot(_) => None,
            })
            .max_by_key(|(_, literal)| literal.len());
        let Some((anchor, literal)) = anchor else {
            return Vec::new();
        };
        let step = literal.chars().next().map_or(1, char::len_utf8);
        let mut found = Vec::new();
        let mut from = 0_usize;
        while let Some(offset) = text.get(from..).and_then(|rest| rest.find(literal)) {
            let at = from.saturating_add(offset);
            from = at.saturating_add(step);
            if let Some(filled) = self.match_at(text, anchor, at) {
                found.push(filled);
            }
        }
        found
    }

    /// The phrasing written at `at`, if the text around the anchor is this phrasing.
    fn match_at<'t>(&'t self, text: &'t str, anchor: usize, at: usize) -> Option<Vec<Filled<'t>>> {
        let mut filled = Vec::new();
        let end = self.match_after(text, (anchor, at), &mut filled)?;
        let start = self.match_before(text, (anchor, at), &mut filled)?;

        let opens_a_word = matches!(self.pieces.first(), Some(Piece::Literal(literal))
            if literal.starts_with(char::is_alphanumeric));
        if opens_a_word
            && text
                .get(..start)
                .and_then(|before| before.chars().next_back())
                .is_some_and(char::is_alphanumeric)
        {
            return None;
        }
        let closes_a_word = matches!(self.pieces.last(), Some(Piece::Literal(literal))
            if literal.ends_with(char::is_alphanumeric));
        if closes_a_word
            && text
                .get(end..)
                .and_then(|after| after.chars().next())
                .is_some_and(char::is_alphanumeric)
        {
            return None;
        }
        filled.sort_by_key(|slot| slot.at);
        Some(filled)
    }
    fn match_after<'t>(
        &'t self,
        text: &'t str,
        position: (usize, usize),
        filled: &mut Vec<Filled<'t>>,
    ) -> Option<usize> {
        let (anchor, at) = position;
        let mut end = at.saturating_add(literal_len(self.pieces.get(anchor)?));
        for index in anchor.saturating_add(1)..self.pieces.len() {
            match self.pieces.get(index)? {
                Piece::Literal(literal) => {
                    if !text.get(end..)?.starts_with(literal.as_str()) {
                        return None;
                    }
                    end = end.saturating_add(literal.len());
                },
                Piece::Slot(key) => {
                    let next = self
                        .pieces
                        .get(index.saturating_add(1))
                        .and_then(literal_of);
                    let stop = forward_token(text, end, next)?;
                    filled.push(Filled {
                        key,
                        token: text.get(end..stop)?,
                        at: end,
                    });
                    end = stop;
                },
            }
        }
        Some(end)
    }

    fn match_before<'t>(
        &'t self,
        text: &'t str,
        position: (usize, usize),
        filled: &mut Vec<Filled<'t>>,
    ) -> Option<usize> {
        let (anchor, at) = position;
        let mut start = at;
        for index in (0..anchor).rev() {
            match self.pieces.get(index)? {
                Piece::Literal(literal) => {
                    if !text.get(..start)?.ends_with(literal.as_str()) {
                        return None;
                    }
                    start = start.checked_sub(literal.len())?;
                },
                Piece::Slot(key) => {
                    let previous = index
                        .checked_sub(1)
                        .and_then(|before| self.pieces.get(before))
                        .and_then(literal_of);
                    let begin = backward_token(text, start, previous)?;
                    filled.push(Filled {
                        key,
                        token: text.get(begin..start)?,
                        at: begin,
                    });
                    start = begin;
                },
            }
        }

        Some(start)
    }
}

/// The verbatim text of a piece, if it is one.
fn literal_of(piece: &Piece) -> Option<&str> {
    match piece {
        Piece::Literal(literal) => Some(literal),
        Piece::Slot(_) => None,
    }
}

/// How long the verbatim text of a piece is.
fn literal_len(piece: &Piece) -> usize {
    literal_of(piece).map_or(0, str::len)
}

/// What a document wrote in one slot of a phrasing.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Filled<'t> {
    /// The key of the fact the slot names.
    key: &'t str,
    /// What the document wrote there.
    token: &'t str,
    /// Where in the flattened text it wrote it.
    at: usize,
}

/// Split a template into its verbatim pieces and its slots.
fn pieces(written: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut literal = String::new();
    let mut characters = written.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '{' if characters.peek() == Some(&'{') => {
                characters.next();
                literal.push('{');
            },
            '}' if characters.peek() == Some(&'}') => {
                characters.next();
                literal.push('}');
            },
            '{' => {
                if !literal.is_empty() {
                    pieces.push(Piece::Literal(normalized(&core::mem::take(&mut literal))));
                }
                let key: String = characters
                    .by_ref()
                    .take_while(|each| *each != '}')
                    .collect();
                pieces.push(Piece::Slot(key));
            },
            other => literal.push(other),
        }
    }
    if !literal.is_empty() {
        pieces.push(Piece::Literal(normalized(&literal)));
    }
    pieces
}

/// Whether the character at a position continues a token a slot could hold.
///
/// Letters, digits and hyphens, so `hundred-and-nineteen` is one token; and a comma between two digits, so `174,570` is one too.
fn continues_token(before: Option<char>, character: char, after: Option<char>) -> bool {
    character.is_alphanumeric()
        || character == '-'
        || (character == ','
            && before.is_some_and(|each| each.is_ascii_digit())
            && after.is_some_and(|each| each.is_ascii_digit()))
}

/// Where a token that begins at `from` ends, given the verbatim text that has to follow it.
///
/// The token is the longest run a slot could hold, cut back to where `next` begins when the run swallowed it: `eleven-kind census` is the token `eleven` before `-kind census`.
fn forward_token(text: &str, from: usize, next: Option<&str>) -> Option<usize> {
    let rest = text.get(from..)?;
    let characters: Vec<(usize, char)> = rest.char_indices().collect();
    let mut run = rest.len();
    for (position, (index, character)) in characters.iter().enumerate() {
        let before = position
            .checked_sub(1)
            .and_then(|previous| characters.get(previous))
            .map(|(_, each)| *each);
        let after = characters
            .get(position.saturating_add(1))
            .map(|(_, each)| *each);
        if !continues_token(before, *character, after) {
            run = *index;
            break;
        }
    }
    let ends = characters
        .iter()
        .map(|(index, _)| *index)
        .skip(1)
        .take_while(|index| *index <= run)
        .chain((run == rest.len()).then_some(run));
    let stop = match next {
        Some(literal) => ends.into_iter().find(|end| {
            rest.get(*end..)
                .is_some_and(|tail| tail.starts_with(literal))
        })?,
        None => run,
    };
    (stop > 0).then(|| from.saturating_add(stop))
}

/// Where a token that ends at `to` begins, given the verbatim text that has to precede it.
fn backward_token(text: &str, to: usize, previous: Option<&str>) -> Option<usize> {
    let head = text.get(..to)?;
    let characters: Vec<(usize, char)> = head.char_indices().collect();
    let mut run = 0_usize;
    for (position, (index, character)) in characters.iter().enumerate().rev() {
        let before = position
            .checked_sub(1)
            .and_then(|earlier| characters.get(earlier))
            .map(|(_, each)| *each);
        let after = characters
            .get(position.saturating_add(1))
            .map(|(_, each)| *each);
        if !continues_token(before, *character, after) {
            run = index.saturating_add(character.len_utf8());
            break;
        }
    }
    let start = match previous {
        Some(literal) => characters
            .iter()
            .map(|(index, _)| *index)
            .filter(|index| *index >= run)
            .find(|index| {
                head.get(..*index)
                    .is_some_and(|before| before.ends_with(literal))
            })?,
        None => run,
    };
    (start < to).then_some(start)
}

/// The key a slot resolves to in one document.
///
/// `locale.this` is the transcription of the engine whose own directory holds the document, which is what "this engine" and "the engine" mean there; anywhere else the phrase names no engine and states nothing this gate can hold.
fn resolved(key: &str, engine: Option<&str>) -> Option<String> {
    match key.strip_suffix(".this") {
        Some(prefix) => engine.map(|engine| format!("{prefix}.{engine}")),
        None => Some(key.to_owned()),
    }
}

/// Every phrasing this gate recognizes as a derived-fact claim.
fn carriers(facts: &Facts) -> Vec<Template> {
    let mut templates: Vec<Template> = FIXED.iter().map(|written| Template::new(written)).collect();
    templates.extend(locale_templates(&facts.engines));
    templates
}

/// Fixed phrasings used by repository prose.
const FIXED: &[&str] = &[
    "inventories {questions} places JLReq permits more than one",
    "{questions} places JLReq permits more than one answer",
    "the {questions} policy questions",
    "the {questions} questions,",
    "these {questions} questions",
    "among the {questions} questions",
    "{questions} JLReq 2020 policy",
    "{questions} stable dotted settings",
    "all {questions} core Style mappings",
    "all {questions} specification questions",
    "the document's {questions} machine-derived questions",
    "JLReq 2020's {questions} derived settings",
    "the {questions} inventoried settings",
    "names {answered} of the {questions} policy questions",
    "all {censuses} censuses",
    "the {censuses} censuses",
    "{censuses} census kinds",
    "{censuses}-kind census",
    "{censuses}-kind registry",
    "{censuses} kinds, {census-requests} requests",
    "{censuses} generators, {census-requests} requests",
    "inventory contains {rules} rules",
    "{editorial} rules are classified editorial",
    "{non-observable} are classified non-observable",
    "{owned} covered rules out of {rules}",
    "with the other {classified} explicitly classified",
    "current {owned}/{rules} conformance-rule ledger",
    "inventory is {owned}/{rules}; {classified} editorial or non-observable",
];

/// Every way a sentence says which transcription an engine reads.
///
/// The Rust engine is named as the Rust engine or the sample engine, and every reference engine by its label and by its directory.
fn locale_templates(engines: &[(String, String)]) -> Vec<Template> {
    const OBJECTS: [&str; 5] = [
        "`spec/captured/table*.{L}.tsv`",
        "`table*.{L}.tsv`",
        "the {L} ones",
        "the {L} side",
        "the {L} transcription",
    ];
    let mut named: Vec<(&str, Vec<String>)> = vec![(
        "rust",
        vec!["rust engine".to_owned(), "sample engine".to_owned()],
    )];
    for (engine, label) in engines {
        named.push((
            engine,
            vec![
                format!("{label} engine"),
                format!("`engines/{engine}/`"),
                format!("`engines/{engine}`"),
            ],
        ));
    }
    let mut subjects: Vec<(&str, String, String)> = Vec::new();
    for (engine, aliases) in &named {
        for alias in aliases {
            subjects.push((engine, alias.clone(), format!("the {alias}")));
        }
    }
    for alias in ["this engine", "the engine"] {
        subjects.push(("this", alias.to_owned(), alias.to_owned()));
    }
    let mut templates = Vec::new();
    for (engine, subject, definite) in &subjects {
        let slot = format!("{{locale.{engine}}}");
        for object in OBJECTS {
            for verb in ["reads", "read"] {
                templates.push(Template::new(&format!(
                    "{subject} {verb} {}",
                    object.replace("{L}", &slot)
                )));
            }
        }
        for reverse in ["one", "ones"] {
            for verb in ["reads", "runs on"] {
                templates.push(Template::new(&format!(
                    "{slot} {reverse} {definite} {verb}"
                )));
            }
        }
    }
    for contextual in [
        "matrices are read in {locale.this}.",
        "matrices are read from the {locale.this} transcriptions",
        "matrices are read from the {{b {locale.this}}} transcriptions",
    ] {
        templates.push(Template::new(contextual));
    }
    templates
}

/// One file's prose, with where it came from.
#[derive(Debug)]
struct Document {
    /// The repository-relative path, with forward slashes.
    relative: String,
    /// Which kind of file it is, and so how much of it is prose.
    kind: Kind,
    /// The prose: the whole of a Markdown or data file, and only the comments of a source file.
    text: String,
}

/// Hold every phrasing, in every document, to the facts it names.
fn carrier_violations(
    facts: &Facts,
    templates: &[Template],
    documents: &[Document],
) -> Vec<String> {
    let mut violations = Vec::new();
    for template in templates {
        for key in template.keys() {
            let first = facts.engines.first().map(|(engine, _)| engine.as_str());
            let known = resolved(key, first).is_some_and(|key| facts.values.contains_key(&key));
            if !known {
                violations.push(format!(
                    "{THIS_FILE}: the phrasing `{written}` names `{key}`, which is no fact \
                     this gate derives",
                    written = template.written
                ));
            }
        }
    }
    for document in documents {
        let flat = flattened(&document.text);
        let engine = facts.engine_of(&document.relative);
        for template in templates {
            for filled in template.matches(&flat.text) {
                let (claim, wrong) = judged(facts, &filled, engine);
                if !claim {
                    continue;
                }
                for (slot, fact) in wrong {
                    violations.push(format!(
                        "{relative}:{line}: says `{written}` where `{phrase}` states {subject}; \
                         {source} states {correct}",
                        relative = document.relative,
                        line = flat.line_at(slot.at),
                        written = slot.token,
                        phrase = template.written,
                        subject = fact.subject,
                        source = fact.source,
                        correct = fact.value.rendered(),
                    ));
                }
            }
        }
    }
    violations
}

/// Whether one match is a claim, and every slot of it that states the wrong fact.
fn judged<'f, 't>(
    facts: &'f Facts,
    filled: &'t [Filled<'t>],
    engine: Option<&str>,
) -> (bool, Vec<(&'t Filled<'t>, &'f Fact)>) {
    let mut wrong = Vec::new();
    for slot in filled {
        let Some(fact) = resolved(slot.key, engine).and_then(|key| facts.values.get(&key)) else {
            return (false, Vec::new());
        };
        match fact.value.judge(slot.token) {
            Judgment::NotClaim => return (false, Vec::new()),
            Judgment::Correct => {},
            Judgment::Stale => wrong.push((slot, fact)),
        }
    }
    (true, wrong)
}

/// What a tracked file is, as far as reading its prose goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A Markdown document, which is prose throughout and may hold a milestone or census table.
    Markdown,
    /// A program's source, whose comments are prose and whose code and string literals are not.
    Source,
    /// Every other text file — a TOML ledger, a workflow, a derived table — which is prose throughout.
    Data,
}

/// The prose of a tracked file: all of a Markdown or data file, and the comments of a program's source.
///
/// A string literal in a program is not prose.
/// A test fixture writes a wrong figure on purpose, and an error message quotes whatever it was given; neither is a sentence the repository states.
/// A data file has no such literals: a ledger's `why` and a workflow's step name are what the file states, so the whole of it is read.
/// Every line keeps its place, so a finding names the line the sentence is on.
fn prose(relative: &str, source: &str) -> (Kind, String) {
    if is_markdown(relative) {
        return (Kind::Markdown, source.to_owned());
    }
    let name = relative.rsplit('/').next().unwrap_or(relative);
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    match (name, extension) {
        (_, Some("rs")) => (Kind::Source, line_comments(source, "//")),
        (_, Some("ml" | "mli")) => (Kind::Source, ocaml_comments(source)),
        (_, Some("rkt")) | ("dune" | "dune-project", _) => {
            (Kind::Source, line_comments(source, ";"))
        },
        (_, Some("sh")) | ("Justfile", _) => (Kind::Source, line_comments(source, "#")),
        _ => (Kind::Data, source.to_owned()),
    }
}

/// The comment on each line, from `marker` on, where the marker is outside a string literal.
fn line_comments(source: &str, marker: &str) -> String {
    let mut prose = String::new();
    for line in source.lines() {
        if let Some(at) = comment_start(line, marker) {
            prose.push_str(line.get(at..).unwrap_or_default());
        }
        prose.push('\n');
    }
    prose
}

/// Where a line's comment opens, if it has one.
fn comment_start(line: &str, marker: &str) -> Option<usize> {
    let mut inside = false;
    let mut escaped = false;
    for (index, character) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' => escaped = true,
            '"' => inside = !inside,
            _ if !inside
                && line
                    .get(index..)
                    .is_some_and(|rest| rest.starts_with(marker)) =>
            {
                return Some(index);
            },
            _ => {},
        }
    }
    None
}

/// The text of every OCaml comment, with everything else blanked and every line kept.
///
/// Comments nest, and a string literal outside one is skipped so that a `"(*"` inside it opens nothing.
/// A character literal is skipped too, because `'"'` is how a JSON writer spells a quote and would otherwise open a string that never closes.
fn ocaml_comments(source: &str) -> String {
    let characters: Vec<char> = source.chars().collect();
    let mut prose = String::with_capacity(source.len());
    let mut depth = 0_usize;
    let mut inside_string = false;
    let mut index = 0_usize;
    while let Some(&character) = characters.get(index) {
        let next = characters.get(index.saturating_add(1)).copied();
        let keep = |output: &mut String, kept: char, level: usize| {
            output.push(if level > 0 || kept == '\n' { kept } else { ' ' });
        };
        if inside_string {
            if character == '\\' {
                keep(&mut prose, character, depth);
                if let Some(escaped) = next {
                    keep(&mut prose, escaped, depth);
                }
                index = index.saturating_add(ESCAPE_CHARACTERS);
                continue;
            }
            if character == '"' {
                inside_string = false;
            }
            keep(&mut prose, character, depth);
            index = index.saturating_add(1);
            continue;
        }
        if character == '(' && next == Some('*') {
            depth = depth.saturating_add(1);
            prose.push_str("  ");
            index = index.saturating_add(COMMENT_DELIMITER_CHARACTERS);
            continue;
        }
        if depth > 0 && character == '*' && next == Some(')') {
            depth = depth.saturating_sub(1);
            prose.push_str("  ");
            index = index.saturating_add(COMMENT_DELIMITER_CHARACTERS);
            continue;
        }
        if depth == 0 && character == '"' {
            inside_string = true;
        } else if depth == 0 && character == '\'' {
            let skip = character_literal(&characters, index);
            if skip > 0 {
                for _ in 0..skip {
                    prose.push(' ');
                }
                index = index.saturating_add(skip);
                continue;
            }
        }
        keep(&mut prose, character, depth);
        index = index.saturating_add(1);
    }
    prose
}

/// How many characters an OCaml character literal opening at `index` spans, or zero when the quote opens none — a type variable such as `'a`.
fn character_literal(characters: &[char], index: usize) -> usize {
    let at = |offset: usize| characters.get(index.saturating_add(offset)).copied();
    if at(1) == Some('\\') {
        return (MIN_ESCAPE_CLOSING_QUOTE_OFFSET..=MAX_ESCAPE_CLOSING_QUOTE_OFFSET)
            .find(|offset| at(*offset) == Some('\''))
            .map_or(0, |offset| offset.saturating_add(1));
    }
    if at(SIMPLE_CHARACTER_CLOSING_QUOTE_OFFSET) == Some('\'') {
        return SIMPLE_CHARACTER_LITERAL_CHARACTERS;
    }
    0
}

/// One Markdown table: its header cells, and each row with the line it is on.
#[derive(Debug)]
struct MarkdownTable {
    /// The line the header row is on.
    line: usize,
    /// The header row's cells.
    header: Vec<String>,
    /// Every body row, with its line number.
    rows: Vec<(usize, Vec<String>)>,
}

/// Every table a Markdown document holds outside a fenced block.
fn markdown_tables(source: &str) -> Vec<MarkdownTable> {
    let mut tables = Vec::new();
    let mut current: Option<MarkdownTable> = None;
    let mut fenced = false;
    for (offset, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
        }
        if fenced || !trimmed.starts_with('|') {
            if let Some(table) = current.take() {
                tables.push(table);
            }
            continue;
        }
        let cells = table_cells(trimmed);
        let separator = cells.iter().all(|cell| {
            !cell.is_empty() && cell.chars().all(|character| "-: ".contains(character))
        });
        match current.as_mut() {
            None => {
                current = Some(MarkdownTable {
                    line: offset.saturating_add(1),
                    header: cells,
                    rows: Vec::new(),
                });
            },
            Some(_) if separator => {},
            Some(table) => table.rows.push((offset.saturating_add(1), cells)),
        }
    }
    if let Some(table) = current {
        tables.push(table);
    }
    tables
}

/// The cells of one table row, trimmed.
fn table_cells(row: &str) -> Vec<String> {
    let inner = row.strip_prefix('|').unwrap_or(row);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    inner
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

/// The count a table cell states, with emphasis, code marks and grouping commas read through.
fn cell_number(cell: &str) -> Option<u64> {
    match cell
        .trim_matches(|character| character == '*' || character == '`')
        .replace(',', "")
        .parse()
    {
        Ok(stated) => Some(stated),
        Err(_) => None,
    }
}

/// The text of a cell that is one code span, such as a census kind.
fn backticked(cell: &str) -> Option<&str> {
    cell.strip_prefix('`')?.strip_suffix('`')
}

/// Every table of `spec/derived/`, by the two names a document gives it: its file name and its path.
fn derived_tables(tracked: &[String]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for path in tracked {
        let Some(name) = path.strip_prefix("spec/derived/") else {
            continue;
        };
        if Path::new(name)
            .extension()
            .is_some_and(|extension| extension == "tsv")
        {
            names.insert(name.to_owned());
            names.insert(path.clone());
        }
    }
    names
}

/// Refuse a table that restates what `docs/generated/engines.md` derives.
///
/// Two kinds are refused, and `relative` is never the generated file itself.
/// A milestone table is one whose first column is `M` and which counts in any of `Cases`, `Cumulative` and `Passing`: each engine's `.ids` files are what it would count.
/// A table of `spec/derived/` is one with a row that names one of its tables in backticks in its first cell and states a figure in another, which is what an engine's startup census checks.
/// Returns how many tables the document holds, and one violation for each it restates.
fn restated_table_violations(
    relative: &str,
    source: &str,
    derived: &BTreeSet<String>,
) -> (usize, Vec<String>) {
    let tables = markdown_tables(source);
    let mut violations = Vec::new();
    for table in &tables {
        let milestone = table.header.first().map(String::as_str) == Some("M")
            && table
                .header
                .iter()
                .any(|cell| matches!(cell.as_str(), "Cases" | "Cumulative" | "Passing"));
        if milestone {
            violations.push(format!(
                "{relative}:{line}: restates a milestone table; {GENERATED} is written from each \
                 engine's .ids files and held to them, so link it instead",
                line = table.line,
                GENERATED = engines::GENERATED
            ));
            continue;
        }
        let figure = table.rows.iter().find(|(_, cells)| {
            cells
                .first()
                .and_then(|cell| backticked(cell))
                .is_some_and(|name| derived.contains(name))
                && cells
                    .iter()
                    .skip(1)
                    .any(|cell| cell.chars().any(|character| character.is_ascii_digit()))
        });
        if let Some((line, cells)) = figure {
            violations.push(format!(
                "{relative}:{line}: restates what {name} holds; {GENERATED} derives every \
                 figure of spec/derived/ an engine's startup census checks, so link it instead",
                name = cells.first().map(String::as_str).unwrap_or_default(),
                GENERATED = engines::GENERATED
            ));
        }
    }
    (tables.len(), violations)
}

/// Require every Markdown table of census kinds to be the census summary.
///
/// A table is one whose first column is `Census` and which has a `Requests` or `Cases` column.
/// Every row states its kind's count, and every kind the summary tabulates has a row: a census the table forgets is not a wrong figure but a missing one, which is how the `policy` census went missing from the OCaml README's table.
fn census_table_violations(
    relative: &str,
    source: &str,
    census: &BTreeMap<String, u64>,
) -> (usize, Vec<String>) {
    let mut found = 0_usize;
    let mut violations = Vec::new();
    for table in markdown_tables(source) {
        if table.header.first().map(String::as_str) != Some("Census") {
            continue;
        }
        let Some(column) = table
            .header
            .iter()
            .position(|cell| cell == "Requests" || cell == "Cases")
        else {
            continue;
        };
        found = found.saturating_add(1);
        let mut seen = BTreeSet::new();
        for (line, cells) in &table.rows {
            let name = cells.first().map(String::as_str).unwrap_or_default();
            let Some(kind) = backticked(name) else {
                continue;
            };
            seen.insert(kind.to_owned());
            let stated = cells.get(column).map(String::as_str).unwrap_or_default();
            match census.get(kind) {
                None => violations.push(format!(
                    "{relative}:{line}: tabulates a census `{kind}`, which {CENSUS_SUMMARY} \
                     does not"
                )),
                Some(expected) if cell_number(stated) != Some(*expected) => {
                    violations.push(format!(
                        "{relative}:{line}: states `{stated}` for the `{kind}` census; \
                         {CENSUS_SUMMARY} states {expected}"
                    ));
                },
                Some(_) => {},
            }
        }
        for kind in census.keys() {
            if !seen.contains(kind) {
                violations.push(format!(
                    "{relative}: a census table has no row for `{kind}`, which \
                     {CENSUS_SUMMARY} tabulates"
                ));
            }
        }
    }
    (found, violations)
}

/// What the path check found.
#[derive(Debug, Default)]
struct PathReport {
    /// Every violation.
    violations: Vec<String>,
    /// How many backticked repository paths the documents name.
    named: usize,
    /// How many documents were held.
    documents: usize,
}

/// The tracked tree, as the path check reads it.
#[derive(Debug, Default)]
struct Tree {
    /// Every tracked file.
    files: BTreeSet<String>,
    /// Every directory holding a tracked file.
    directories: BTreeSet<String>,
    /// Every first path component a tracked file has.
    roots: BTreeSet<String>,
}

impl Tree {
    /// The tree the tracked paths make.
    fn new(tracked: &[String]) -> Self {
        let mut tree = Self::default();
        for path in tracked {
            tree.files.insert(path.clone());
            let mut parts: Vec<&str> = path.split('/').collect();
            if let Some(first) = parts.first() {
                tree.roots.insert((*first).to_owned());
            }
            parts.pop();
            while !parts.is_empty() {
                tree.directories.insert(parts.join("/"));
                parts.pop();
            }
        }
        tree
    }

    /// The repository path a backticked span names, if it names one.
    ///
    /// A span names a path when its first component is one the tree has, or when it is a tracked file at the root: `crates/jlreq-unit/` and `Justfile` are paths, and `pipeline.rs` and `cargo run -p xtask` are not.
    /// A line suffix (`:42`) or an anchor (`#usage`) is read through.
    fn path_in(&self, span: &str) -> Option<String> {
        let span = span.trim().trim_start_matches("./");
        if span.is_empty()
            || span
                .chars()
                .any(|character| character.is_whitespace() || "\"'()=,;$%{}".contains(character))
            || span.contains("::")
        {
            return None;
        }
        let span = span.split('#').next().unwrap_or(span);
        let span = match span.split_once(':') {
            Some((path, suffix))
                if suffix
                    .chars()
                    .all(|character| character.is_ascii_digit() || character == '-') =>
            {
                path
            },
            Some(_) => return None,
            None => span,
        };
        let (first, rest) = span.split_once('/').unwrap_or((span, ""));
        let rooted = !rest.is_empty() && self.roots.contains(first);
        (rooted || self.files.contains(span)).then(|| span.to_owned())
    }

    /// Whether the tree holds what `path` names.
    ///
    /// A `*` or a `<placeholder>` matches any run of one component's characters, and `docs/adr/0013` is how CONTRIBUTING.md tells prose to cite an ADR.
    fn holds(&self, path: &str) -> bool {
        let path = path.trim_end_matches('/');
        if path.contains('*') || path.contains('<') {
            let pattern = placeholders(path);
            return self
                .files
                .iter()
                .chain(&self.directories)
                .any(|candidate| glob(&pattern, candidate));
        }
        if self.files.contains(path) || self.directories.contains(path) {
            return true;
        }
        path.strip_prefix("docs/adr/").is_some_and(|number| {
            number.len() == ADR_NUMBER_DIGITS && number.bytes().all(|b| b.is_ascii_digit())
        }) && self
            .files
            .iter()
            .any(|file| file.starts_with(&format!("{path}-")))
    }
}

/// A path with every `<placeholder>` written as the `*` it stands for.
fn placeholders(path: &str) -> String {
    let mut pattern = String::new();
    let mut inside = false;
    for character in path.chars() {
        match character {
            '<' => {
                inside = true;
                pattern.push('*');
            },
            '>' => inside = false,
            _ if inside => {},
            other => pattern.push(other),
        }
    }
    pattern
}

/// Whether `candidate` matches `pattern`, component by component, where `*` matches any run within one.
fn glob(pattern: &str, candidate: &str) -> bool {
    let patterns: Vec<&str> = pattern.split('/').collect();
    let parts: Vec<&str> = candidate.split('/').collect();
    patterns.len() == parts.len()
        && patterns
            .iter()
            .zip(&parts)
            .all(|(component, part)| component_glob(component, part))
}

/// Whether one path component matches one pattern component.
fn component_glob(pattern: &str, part: &str) -> bool {
    let mut pieces = pattern.split('*');
    let Some(first) = pieces.next() else {
        return pattern == part;
    };
    let Some(mut rest) = part.strip_prefix(first) else {
        return false;
    };
    let pieces: Vec<&str> = pieces.collect();
    let Some((last, middle)) = pieces.split_last() else {
        return rest.is_empty();
    };
    for piece in middle {
        match rest.find(piece) {
            Some(at) => rest = rest.get(at.saturating_add(piece.len())..).unwrap_or(""),
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// One document the path check holds, read.
#[derive(Debug)]
struct PathDocument {
    /// Whether its status says it is superseded.
    superseded: bool,
    /// The paths its header lists as deliberately not in the tree, with the line each is on.
    absent: Vec<(usize, String)>,
    /// Every backticked repository path outside a fenced block, with the line it is on.
    named: Vec<(usize, String)>,
}

/// Read a document's header bullets and the paths its prose names.
///
/// The header is everything before the first `## ` heading: the ADR's title and its bullets.
/// A bullet runs on over the indented lines after it.
fn path_document(source: &str, tree: &Tree) -> PathDocument {
    let mut document = PathDocument {
        superseded: false,
        absent: Vec::new(),
        named: Vec::new(),
    };
    let mut in_header = true;
    let mut bullet = "";
    let mut fenced = false;
    for (offset, line) in source.lines().enumerate() {
        let number = offset.saturating_add(1);
        if line.starts_with("## ") {
            in_header = false;
        }
        if in_header {
            if line.starts_with("- ") {
                bullet = line;
            } else if !line.starts_with("  ") {
                bullet = "";
            }
            if line.starts_with("- Status:")
                && line
                    .trim_start_matches("- Status:")
                    .trim()
                    .to_lowercase()
                    .starts_with("superseded")
            {
                document.superseded = true;
            }
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let marked = in_header
            && ABSENCE_MARKERS
                .iter()
                .any(|marker| bullet.starts_with(marker));
        for span in backticked_spans(line) {
            if let Some(path) = tree.path_in(span) {
                if marked {
                    document.absent.push((number, path));
                } else {
                    document.named.push((number, path));
                }
            }
        }
    }
    document
}

/// Every single-backtick code span on one line.
fn backticked_spans(line: &str) -> Vec<&str> {
    let mut spans = Vec::new();
    let mut rest = line;
    while let Some((_, after)) = rest.split_once('`') {
        let Some((span, remainder)) = after.split_once('`') else {
            break;
        };
        spans.push(span);
        rest = remainder;
    }
    spans
}

/// Require every path an accepted ADR or a design document names to exist, or to be marked as absent.
///
/// `read` reads one tracked file, and `ignored` answers which of the paths it is given git ignores; both are the checkout's in the gate and a fixture's in a test.
/// A marked path that exists is a violation too: the header claims the tree lacks it, and the moment that stops being true the marker is a stale sentence of its own.
/// A path git ignores — `spec/upstream/`, where a developer drops the PDFs — names something that is outside the tree by design, and is passed over.
fn held_path_violations(
    tracked: &[String],
    mut read: impl FnMut(&str) -> io::Result<String>,
    ignored: impl FnOnce(&[String]) -> io::Result<BTreeSet<String>>,
) -> io::Result<PathReport> {
    let tree = Tree::new(tracked);
    let mut report = PathReport::default();
    let mut unresolved: Vec<(String, usize, String)> = Vec::new();
    for relative in tracked {
        let held = PATH_HOLDING
            .iter()
            .any(|directory| relative.starts_with(directory))
            && is_markdown(relative);
        if !held {
            continue;
        }
        let source = read(relative)?;
        let document = path_document(&source, &tree);
        if document.superseded {
            continue;
        }
        report.documents = report.documents.saturating_add(1);
        report.named = report.named.saturating_add(document.named.len());
        let absent: BTreeSet<&str> = document
            .absent
            .iter()
            .map(|(_, path)| path.as_str())
            .collect();
        for (line, path) in &document.absent {
            if tree.holds(path) {
                report.violations.push(format!(
                    "{relative}:{line}: lists `{path}` as not in the tree, and the tree holds \
                     it; remove it from the header's marker"
                ));
            }
        }
        for (line, path) in document.named {
            if !absent.contains(path.as_str()) && !tree.holds(&path) {
                unresolved.push((relative.clone(), line, path));
            }
        }
    }
    let ignored = ignored(
        &unresolved
            .iter()
            .map(|(_, _, path)| path.clone())
            .collect::<Vec<_>>(),
    )?;
    for (relative, line, path) in unresolved {
        if ignored.contains(&path) {
            continue;
        }
        report.violations.push(format!(
            "{relative}:{line}: names `{path}`, which is not in the tree; correct the path, or \
             list it in a `- Not built:` or `- Retired:` bullet of the header if the document \
             describes something that does not exist"
        ));
    }
    Ok(report)
}

/// Which of `paths` git ignores, asked of the repository's own ignore rules.
///
/// Each path is asked twice, bare and as a directory, because `/spec/upstream/` only ignores a directory and a path that does not exist is neither.
fn ignored_paths(root: &Path, paths: &[String]) -> io::Result<BTreeSet<String>> {
    if paths.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut lines = Vec::new();
    for path in paths {
        let bare = path.trim_end_matches('/');
        lines.push(bare.to_owned());
        lines.push(format!("{bare}/"));
    }
    let input = format!("{}\n", lines.join("\n"));
    let output = process::git_with_input(root, &["check-ignore", "--no-index", "--stdin"], input)?;

    if !matches!(output.code, Some(0 | 1)) {
        return Err(io::Error::other(format!(
            "git check-ignore failed: {}",
            output.stderr_text()?.trim()
        )));
    }
    let answered: BTreeSet<String> = output
        .stdout_text()?
        .lines()
        .map(|line| line.trim_end_matches('/').to_owned())
        .collect();
    Ok(paths
        .iter()
        .filter(|path| answered.contains(path.trim_end_matches('/')))
        .cloned()
        .collect())
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        io,
    };

    use crate::engines::{self, Locale};
    use crate::shared;

    use super::{
        CENSUS_SUMMARY, Document, Facts, Judgment, Kind, POLICY_QUESTIONS, PROTOCOL_SUITE, Piece,
        RULE_INVENTORY, RULE_LEDGER, THIS_FILE, Template, Tree, Value, carrier_violations,
        carriers, census_counts, census_table_violations, component_glob, derived_tables,
        flattened, glob, held_path_violations, ignored_paths, inspect, ledger_tables,
        path_document, pieces, placeholders, prose, restated_table_violations, run, spelled,
        suite_questions, tsv_rows,
    };

    /// A fact table holding the figures the fixtures below are written against.
    fn fixture_facts() -> Facts {
        let mut facts = Facts::default();
        facts.insert(
            super::FactName::new("questions", "policy questions"),
            POLICY_QUESTIONS,
            Value::Count(23),
        );
        facts.insert(
            super::FactName::new("answered", "answered questions"),
            PROTOCOL_SUITE,
            Value::Count(22),
        );
        facts.insert(
            super::FactName::new("censuses", "census kinds"),
            CENSUS_SUMMARY,
            Value::Count(11),
        );
        facts.insert(
            super::FactName::new("census-requests", "census requests"),
            CENSUS_SUMMARY,
            Value::Count(174_570),
        );
        facts.insert(
            super::FactName::new("rules", "inventoried rules"),
            RULE_INVENTORY,
            Value::Count(106),
        );
        facts.insert(
            super::FactName::new("owned", "covered rules"),
            RULE_LEDGER,
            Value::Count(101),
        );
        facts.insert(
            super::FactName::new("editorial", "editorial rules"),
            RULE_LEDGER,
            Value::Count(3),
        );
        facts.insert(
            super::FactName::new("non-observable", "non-observable rules"),
            RULE_LEDGER,
            Value::Count(2),
        );
        facts.insert(
            super::FactName::new("classified", "classified rules"),
            RULE_LEDGER,
            Value::Count(5),
        );
        for (engine, locale) in [
            ("rust", Locale::English),
            ("ocaml", Locale::Japanese),
            ("racket", Locale::English),
        ] {
            facts.insert(
                super::FactName::new(&format!("locale.{engine}"), "a locale"),
                "a reader",
                Value::Locale(locale),
            );
        }
        facts.engines = vec![
            ("ocaml".to_owned(), "OCaml".to_owned()),
            ("racket".to_owned(), "Racket".to_owned()),
        ];
        facts.census.insert("spacing".to_owned(), 3174);
        facts.census.insert("policy".to_owned(), 49_197);
        facts
    }

    /// Every stale derived fact the fixed and generated phrasings report.
    fn findings(relative: &str, text: &str) -> Vec<String> {
        let facts = fixture_facts();
        let templates = carriers(&facts);
        carrier_violations(
            &facts,
            &templates,
            &[Document {
                relative: relative.to_owned(),
                kind: prose(relative, "").0,
                text: text.to_owned(),
            }],
        )
        .into_iter()
        .collect()
    }

    #[test]
    fn a_count_is_spelled_the_way_this_repository_spells_it() {
        for (value, word) in [
            (0_usize, "zero"),
            (9, "nine"),
            (19, "nineteen"),
            (20, "twenty"),
            (23, "twenty-three"),
            (89, "eighty-nine"),
            (99, "ninety-nine"),
            (100, "hundred"),
            (101, "hundred-and-one"),
            (119, "hundred-and-nineteen"),
            (174, "hundred-and-seventy-four"),
            (200, "two-hundred"),
            (999, "nine-hundred-and-ninety-nine"),
        ] {
            assert_eq!(spelled(value).as_deref(), Some(word), "{value}");
        }
        assert_eq!(spelled(1_000), None, "there is no spelling past a thousand");
    }

    /// A claim that wrapped, and a comment marker, are still one claim, and a line number is a line number past a multi-byte character.
    #[test]
    fn a_sentence_is_read_as_one_line_however_it_was_written() {
        let source = "/// §3.1.2 — the suite names **twenty-one**\n/// of the twenty-three policy\n/// questions.\n";
        let flat = flattened(source);
        assert!(
            flat.text
                .contains("names twenty-one of the twenty-three policy questions"),
            "{text:?}",
            text = flat.text
        );
        let template = Template::new("names {answered} of the {questions}");
        let found = template.matches(&flat.text);
        let slots = found.first().expect("the claim is present");
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[0].token, "twenty-one");
        assert_eq!(flat.line_at(slots[0].at), 1, "the line the claim opens on");
        assert_eq!(slots[1].token, "twenty-three");
        assert_eq!(
            flat.line_at(slots[1].at),
            2,
            "the line that word is written on"
        );
    }

    /// The reason a substring search cannot be used for a count spelled out in words.
    #[test]
    fn a_count_inside_a_longer_count_is_not_that_count() {
        let tokens = |template: &str, text: &str| {
            Template::new(template)
                .matches(&flattened(text).text)
                .into_iter()
                .map(|slots| {
                    slots
                        .iter()
                        .map(|slot| slot.token.to_owned())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            tokens(
                "these {questions} questions",
                "among these twenty-three questions\n"
            ),
            [["twenty-three"]],
            "`twenty-three` is one word, not `three` with something in front of it"
        );
        assert_eq!(
            tokens("{censuses}-kind census", "the eleven-kind census\n"),
            [["eleven"]],
            "a hyphen that opens the verbatim text ends the token"
        );
        assert_eq!(
            tokens(
                "{censuses} kinds, {census-requests} requests",
                "11 kinds, 174,570 requests\n"
            ),
            [["11", "174,570"]],
            "a grouping comma stays inside a figure and a separating one does not"
        );
        assert_eq!(
            tokens("all {censuses} censuses", "overall eleven censuses\n"),
            Vec::<Vec<String>>::new(),
            "a phrasing opens on a word boundary"
        );
    }

    /// Both spellings of a count, and neither a figure in some other spelling nor a word that is not one.
    #[test]
    fn a_figure_is_held_in_digits_and_in_words() {
        let count = Value::Count(23);
        assert_eq!(count.judge("23"), Judgment::Correct);
        assert_eq!(count.judge("twenty-three"), Judgment::Correct);
        assert_eq!(count.judge("22"), Judgment::Stale);
        assert_eq!(count.judge("twenty-two"), Judgment::Stale);
        assert_eq!(
            count.judge("twenty-and-three"),
            Judgment::Stale,
            "not the house spelling"
        );
        assert_eq!(
            count.judge("several"),
            Judgment::NotClaim,
            "not a figure at all"
        );
        assert_eq!(Value::Count(174_570).judge("174,570"), Judgment::Correct);
        let locale = Value::Locale(Locale::English);
        assert_eq!(locale.judge("english"), Judgment::Correct);
        assert_eq!(locale.judge("ja"), Judgment::Stale);
        assert_eq!(locale.judge("same"), Judgment::NotClaim);
    }

    /// The stale sentences this gate was written against, each reported where it stands.
    #[test]
    fn the_known_stale_figures_are_reported() {
        {
            let conformance = "- either a dated Style profile or any of the 22 stable dotted settings.\n\n\
                 The generated inventory contains 106 rules: the built-in protocol-v1 suite has 89 non-empty\n\
                 black-box cases that directly name all 100 mechanically observable rules, three rules are\n\
                 classified editorial, three are classified non-observable, and none is deferred.\n";
            let found = findings("docs/design/conformance.md", conformance);
            assert_eq!(found.len(), 2, "{found:#?}");
            assert!(
                found[0].contains("docs/design/conformance.md:1: says `22`"),
                "{found:#?}"
            );
            assert!(
                found.iter().any(|each| each.contains(":5: says `three`")),
                "{found:#?}"
            );
        }

        {
            let architecture = "The 22 JLReq 2020 policy choices remain dedicated enums.\n\
                 The conformance inventory remains 100 covered rules out of 106, with the other six\n\
                 explicitly classified in the ledger.\n";
            let found = findings("ARCHITECTURE.md", architecture);
            assert_eq!(found.len(), 3, "{found:#?}");
        }

        {
            let comment = "(* SPDX *)\n\n(** The twenty-two places JLReq permits more than one answer. *)\nlet x = \"the twenty-two places JLReq permits more than one answer\"\n";
            let found = findings(
                "engines/ocaml/lib/style.ml",
                &prose("engines/ocaml/lib/style.ml", comment).1,
            );
            assert_eq!(
                found.len(),
                1,
                "the comment and not the string literal: {found:#?}"
            );
            assert!(found[0].contains("style.ml:3:"), "{found:#?}");
        }

        {
            let spine = "The exact facade and core exports, together with all 22 core Style mappings, are\nfrozen in `docs/public-api.toml`.\n";
            let found = findings("docs/design/api-spine.md", spine);
            assert_eq!(found.len(), 1, "{found:#?}");
            assert!(found[0].contains("api-spine.md:1: says `22`"), "{found:#?}");
        }
        {
            let gate = "// SPDX\n\n//! Holds the bidirectional mapping from all 22 specification questions to Style enums.\nconst X: &str = \"all 22 specification questions\";\n";
            let found = findings("xtask/src/api.rs", &prose("xtask/src/api.rs", gate).1);
            assert_eq!(
                found.len(),
                1,
                "the doc comment and not the string literal: {found:#?}"
            );
            assert!(found[0].contains("api.rs:3: says `22`"), "{found:#?}");
        }
    }

    /// Correct and absent claims are both valid.
    #[test]
    fn only_present_stale_claims_are_findings() {
        let facts = fixture_facts();
        let templates = vec![Template::new("the {questions} policy questions")];
        let correct = Document {
            relative: "README.md".to_owned(),
            kind: Kind::Markdown,
            text: "all of the twenty-three policy questions\n".to_owned(),
        };
        assert_eq!(
            carrier_violations(&facts, &templates, &[correct]),
            Vec::<String>::new()
        );
        let unrelated = Document {
            relative: "README.md".to_owned(),
            kind: Kind::Markdown,
            text: "nothing about questions here\n".to_owned(),
        };
        assert_eq!(
            carrier_violations(&facts, &templates, &[unrelated]),
            Vec::<String>::new()
        );
    }

    /// A phrasing naming no fact this gate derives is a defect of the gate, reported as one.
    #[test]
    fn a_phrasing_naming_an_unknown_fact_is_reported() {
        let facts = fixture_facts();
        let templates = vec![Template::new("the {nothing} things")];
        let found = carrier_violations(&facts, &templates, &[]);
        assert!(
            found.iter().any(|each| each.contains("names `nothing`")),
            "{found:#?}"
        );
    }

    /// ADR 0024's sentence, which said both reference engines read the Japanese transcription.
    #[test]
    fn a_locale_an_engine_does_not_read_is_reported() {
        let adr = "the sample engine reads\n`spec/captured/table*.en.tsv`; `engines/ocaml/` and `engines/racket/` read\n`spec/captured/table*.ja.tsv`.\n";
        let found = findings("docs/adr/0024-independent-reference-engines.md", adr);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].contains(":3: says `ja`"), "{found:#?}");
        assert!(
            found[0].contains("the Racket engine") || found[0].contains("a locale"),
            "{found:#?}"
        );

        let racket =
            "**This engine reads the Japanese ones**, and its tests build the English ones.\n";
        assert_eq!(findings("engines/racket/README.md", racket).len(), 1);
        assert_eq!(findings("engines/ocaml/README.md", racket).len(), 0);
        assert_eq!(
            findings("Justfile", "# the Japanese one this engine reads\n").len(),
            0
        );
        assert_eq!(
            findings(
                "engines/ocaml/README.md",
                "against the English ones the engine runs on\n"
            )
            .len(),
            1
        );
        assert_eq!(
            findings(
                "engines/ocaml/lib/tables.ml",
                "The captured matrices are read from the {b English} transcriptions.\n"
            )
            .len(),
            1,
            "a brace the phrasing itself contains is written doubled"
        );
    }

    #[test]
    fn a_template_is_split_into_what_it_states_and_where_its_facts_go() {
        assert_eq!(
            pieces("the {questions} Policy  questions"),
            vec![
                Piece::Literal("the ".to_owned()),
                Piece::Slot("questions".to_owned()),
                Piece::Literal(" policy questions".to_owned()),
            ]
        );
        assert_eq!(
            pieces("read from the {{b {locale.this}}} ones"),
            vec![
                Piece::Literal("read from the {b ".to_owned()),
                Piece::Slot("locale.this".to_owned()),
                Piece::Literal("} ones".to_owned()),
            ]
        );
        assert_eq!(
            pieces("`table*.{L}.tsv`"),
            vec![
                Piece::Literal("`table.".to_owned()),
                Piece::Slot("L".to_owned()),
                Piece::Literal(".tsv`".to_owned()),
            ],
            "emphasis is dropped from a phrasing exactly as it is from a file"
        );
    }

    /// Markdown and data files whole, and only the comments of a program's source.
    #[test]
    fn prose_is_markdown_data_and_comments() {
        assert_eq!(
            prose("docs/a.md", "all of it\n"),
            (Kind::Markdown, "all of it\n".to_owned())
        );
        assert_eq!(
            prose(
                "xtask/src/a.rs",
                "let a = \"// not\"; // yes\n/// doc\nlet b = 1;\n"
            ),
            (Kind::Source, "// yes\n/// doc\n\n".to_owned())
        );
        assert_eq!(
            prose(
                "engines/racket/a.rkt",
                "(define s \"; not\") ; yes\n#\\; ;; also\n"
            ),
            (Kind::Source, "; yes\n;; also\n".to_owned())
        );
        assert_eq!(
            prose("Justfile", "# yes\nrecipe:\n    echo \"# not\"\n"),
            (Kind::Source, "# yes\n\n\n".to_owned())
        );
        assert_eq!(
            prose("scripts/a.sh", "# yes\nprintf '%s' \"# not\"\n"),
            (Kind::Source, "# yes\n\n".to_owned())
        );
        assert_eq!(
            prose("engines/ocaml/lib/dune", "; yes\n(rule)\n"),
            (Kind::Source, "; yes\n\n".to_owned())
        );
        let ledger = "# a header\n[[owned]]\nwhy = \"the twenty-two derived settings\"\n";
        assert_eq!(
            prose("docs/conformance-deferrals.toml", ledger),
            (Kind::Data, ledger.to_owned()),
            "a ledger's `why` is what the ledger states"
        );
        assert_eq!(
            prose(".github/workflows/ci.yml", "name: all 119 cases\n").0,
            Kind::Data
        );
        assert_eq!(
            prose("spec/derived/rules.tsv", "# a header\n").0,
            Kind::Data
        );
        let ocaml = "let q = '\"' (* one (* nested *) two *)\nlet s = \"(* not *)\" (** doc *)\nlet f 'a = 'a'\n";
        let (kind, comments) = prose("engines/ocaml/lib/a.ml", ocaml);
        assert_eq!(kind, Kind::Source);
        assert_eq!(comments.lines().count(), 3, "{comments:?}");
        let words: Vec<&str> = comments.split_whitespace().collect();
        assert_eq!(words, ["one", "nested", "two", "*", "doc"], "{comments:?}");
    }

    /// A fixture checkout: the tracked paths, and a reader that reads only them and refuses anything else.
    fn fixture_checkout(
        files: &[(&str, &str)],
    ) -> (Vec<String>, impl FnMut(&str) -> io::Result<String> + use<>) {
        let sources: BTreeMap<String, String> = files
            .iter()
            .map(|(path, source)| ((*path).to_owned(), (*source).to_owned()))
            .collect();
        let tracked = sources.keys().cloned().collect();
        let read = move |path: &str| {
            sources.get(path).cloned().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("the fixture holds no {path}"),
                )
            })
        };
        (tracked, read)
    }

    /// The milestone and startup tables both engine READMEs carried, refused wherever they stand but in the generated file.
    #[test]
    fn a_restated_table_is_refused() {
        let derived = derived_tables(&[
            "spec/derived/questions.tsv".to_owned(),
            "spec/derived/README.md".to_owned(),
            "spec/captured/table1.en.tsv".to_owned(),
        ]);
        assert_eq!(
            derived.iter().map(String::as_str).collect::<Vec<_>>(),
            ["questions.tsv", "spec/derived/questions.tsv"]
        );
        let readme = "# Engine\n\n\
             | M | Subject | Cases | Cumulative |\n| --- | --- | ---: | ---: |\n| M1 | core | 29 | 29 |\n\n\
             | M | Subject | Passing |\n| --- | --- | --- |\n| M1 | core | 29 / 29 |\n\n\
             | Table | Measured |\n| --- | --- |\n| `folding.tsv` | 226 |\n| `questions.tsv` | 23 |\n\n\
             | M | Subject |\n| --- | --- |\n| M1 | core |\n\n\
             | Table | Measured |\n| --- | --- |\n| `questions.tsv` | the inventory |\n| `other.tsv` | 3 |\n";
        let (read, violations) =
            restated_table_violations("engines/ocaml/README.md", readme, &derived);
        assert_eq!(read, 5, "every table is read");
        assert_eq!(violations.len(), 3, "{violations:#?}");
        assert!(
            violations[0].starts_with(
                "engines/ocaml/README.md:3: restates a milestone table; docs/generated/engines.md"
            ),
            "{violations:#?}"
        );
        assert!(
            violations[1].starts_with("engines/ocaml/README.md:7: restates a milestone table"),
            "{violations:#?}"
        );
        assert!(
            violations[2]
                .starts_with("engines/ocaml/README.md:14: restates what `questions.tsv` holds"),
            "the first row naming a table of spec/derived/ with a figure: {violations:#?}"
        );
        assert_eq!(
            restated_table_violations("x.md", "no table here\n", &derived),
            (0, Vec::new())
        );
    }

    /// The census table the OCaml README carried, with two stale counts and no `policy` row.
    #[test]
    fn a_census_table_is_the_census_summary() {
        let facts = fixture_facts();
        let stale = "| Census | Requests | What one answer is |\n| --- | ---: | --- |\n| `spacing` | 2,116 | pairs |\n| `tabs` | 1 | x |\n";
        let (found, violations) =
            census_table_violations("engines/ocaml/README.md", stale, &facts.census);
        assert_eq!(found, 1);
        assert_eq!(violations.len(), 3, "{violations:#?}");
        assert!(
            violations[0].contains(":3: states `2,116` for the `spacing` census"),
            "{violations:#?}"
        );
        assert!(
            violations[1].contains(":4: tabulates a census `tabs`"),
            "{violations:#?}"
        );
        assert!(
            violations[2].contains("no row for `policy`"),
            "{violations:#?}"
        );
        let right =
            "| Census | Requests |\n| --- | ---: |\n| `spacing` | 3,174 |\n| `policy` | 49197 |\n";
        assert_eq!(
            census_table_violations("x.md", right, &facts.census),
            (1, Vec::new())
        );
        let summary = "| Census | Cases | A |\n| --- | ---: | ---: |\n| `spacing` | 3174 | 0 |\n| **Total** | **3174** | **0** |\n";
        let (counts, total) = census_counts(summary);
        assert_eq!(counts.get("spacing"), Some(&3174));
        assert_eq!(total, 3174);
    }

    /// A fixture tree, and the paths an ADR names in it.
    #[test]
    fn a_named_path_exists_or_is_marked_absent() {
        let tree = Tree::new(&[
            "Justfile".to_owned(),
            "docs/adr/0013-rules.md".to_owned(),
            "docs/public-api.toml".to_owned(),
            "spec/captured/table1.en.tsv".to_owned(),
            "crates/jlreq-core/src/lib.rs".to_owned(),
        ]);
        for (span, path) in [
            ("docs/api-frozen.toml", Some("docs/api-frozen.toml")),
            (
                "crates/jlreq-core/src/lib.rs:42",
                Some("crates/jlreq-core/src/lib.rs"),
            ),
            ("Justfile", Some("Justfile")),
            (
                "./docs/public-api.toml#frozen",
                Some("docs/public-api.toml"),
            ),
            ("pipeline.rs", None),
            ("cargo run -p xtask", None),
            ("jlreq_core::style", None),
            ("proofs/lean", None),
            ("%{project_root}/spec/x", None),
        ] {
            assert_eq!(tree.path_in(span).as_deref(), path, "{span}");
        }
        assert!(tree.holds("crates/jlreq-core/src/"));
        assert!(tree.holds("spec/captured/table*.en.tsv"));
        assert!(tree.holds("spec/captured/table<N>.en.tsv"));
        assert!(!tree.holds("spec/captured/table*.fr.tsv"));
        assert!(
            tree.holds("docs/adr/0013"),
            "the citation CONTRIBUTING.md prescribes"
        );
        assert!(!tree.holds("docs/adr/0014"));
        assert!(!tree.holds("docs/api-frozen.toml"));

        let adr = "# ADR-0011: axes\n\n- Status: accepted\n- Not built: `docs/api-frozen.toml` and\n  `docs/scalar-sites.toml`, which ADR 0036 restates.\n- Date: 2026-08-05\n\n## Decision\n\n`docs/api-frozen.toml` names them, `docs/public-api.toml` lists them and `docs/direction-sites.toml` holds them.\n\n```text\n`docs/in-a-fence.toml`\n```\n";
        let document = path_document(adr, &tree);
        assert!(!document.superseded);
        assert_eq!(
            document.absent,
            vec![
                (4, "docs/api-frozen.toml".to_owned()),
                (5, "docs/scalar-sites.toml".to_owned())
            ]
        );
        assert_eq!(
            document.named,
            vec![
                (10, "docs/api-frozen.toml".to_owned()),
                (10, "docs/public-api.toml".to_owned()),
                (10, "docs/direction-sites.toml".to_owned()),
            ]
        );
        let superseded = path_document(
            "# ADR\n\n- Status: superseded by ADR 0022;\n  kept\n\n`docs/gone.toml`\n",
            &tree,
        );
        assert!(superseded.superseded);
    }

    /// The path check's decision, against a fixture checkout and a fixture of what git ignores.
    #[test]
    fn a_named_path_is_held_to_the_tree() {
        let accepted = "# ADR-0011: axes\n\n- Status: accepted\n- Not built: `docs/api-frozen.toml` and\n  `docs/public-api.toml`, which ADR 0036 restates.\n\n## Decision\n\n`docs/api-frozen.toml` is planned, `Justfile` runs it, `docs/scalar-sites.toml` is not there,\nand `spec/upstream/jlreq.pdf` is where a developer drops the PDF.\n";
        let superseded = "# ADR-0003: old\n\n- Status: superseded by ADR 0011\n\n## Decision\n\n`docs/gone.toml` held it.\n";
        let design = "# Pipeline\n\nSee `docs/design/missing.md` and `docs/adr/0011`.\n";
        let (mut tracked, read) = fixture_checkout(&[
            ("Justfile", ""),
            ("docs/adr/0003-old.md", superseded),
            ("docs/adr/0011-axes.md", accepted),
            ("docs/design/pipeline.md", design),
            ("docs/public-api.toml", ""),
            ("spec/derived/rules.tsv", ""),
        ]);

        tracked.push("docs/other/notes.md".to_owned());
        tracked.push("docs/adr/0011-axes.txt".to_owned());
        let mut asked = Vec::new();
        let report = held_path_violations(&tracked, read, |paths| {
            asked.extend_from_slice(paths);
            Ok(paths
                .iter()
                .filter(|path| path.starts_with("spec/upstream/"))
                .cloned()
                .collect())
        })
        .expect("only the held documents are read");
        assert_eq!(
            report.violations,
            vec![
                "docs/adr/0011-axes.md:5: lists `docs/public-api.toml` as not in the tree, and \
                 the tree holds it; remove it from the header's marker"
                    .to_owned(),
                "docs/adr/0011-axes.md:9: names `docs/scalar-sites.toml`, which is not in the \
                 tree; correct the path, or list it in a `- Not built:` or `- Retired:` bullet of \
                 the header if the document describes something that does not exist"
                    .to_owned(),
                "docs/design/pipeline.md:3: names `docs/design/missing.md`, which is not in the \
                 tree; correct the path, or list it in a `- Not built:` or `- Retired:` bullet of \
                 the header if the document describes something that does not exist"
                    .to_owned(),
            ],
            "an existing marked path and two missing unmarked ones, and nothing from the \
             superseded ADR, the ignored PDF, or the planned path"
        );
        assert_eq!(
            asked,
            [
                "docs/scalar-sites.toml",
                "spec/upstream/jlreq.pdf",
                "docs/design/missing.md"
            ],
            "git is asked about the unresolved paths and no others"
        );
        assert_eq!(report.documents, 2, "the superseded ADR is not held");
        assert_eq!(
            report.named, 6,
            "four paths in the ADR's decision and two in the design document"
        );
    }

    /// The checkout's own ignore rules, which are what put `spec/upstream/` outside the tree.
    #[test]
    fn a_path_git_ignores_is_outside_the_tree() {
        let root = shared::workspace_root().expect("the workspace root");
        let ignored = ignored_paths(
            &root,
            &[
                "spec/upstream/jlreq.pdf".to_owned(),
                "spec/upstream".to_owned(),
                "docs/nowhere.toml".to_owned(),
            ],
        )
        .expect("git answers");
        assert_eq!(
            ignored.into_iter().collect::<Vec<_>>(),
            ["spec/upstream", "spec/upstream/jlreq.pdf"]
        );
        assert_eq!(
            ignored_paths(&root, &[]).expect("nothing to ask"),
            BTreeSet::new()
        );
    }

    #[test]
    fn a_component_glob_matches_one_component() {
        assert!(component_glob("table*.en.tsv", "table1.en.tsv"));
        assert!(component_glob("*", "anything"));
        assert!(component_glob("a*b*c", "aXbYc"));
        assert!(!component_glob("a*b*c", "aXcYb"));
        assert!(!component_glob("table*.en.tsv", "table1.ja.tsv"));
        assert!(glob("engines/*/milestones", "engines/ocaml/milestones"));
        assert!(!glob("engines/*", "engines/ocaml/milestones"));
        assert_eq!(
            placeholders("spec/table<N>.<locale>.tsv"),
            "spec/table*.*.tsv"
        );
    }

    #[test]
    fn count_only_decoded_style_keys_in_the_request() {
        let suite = concat!(
            r#"{"request":{"style" : { "profile":"}", "ruby.alignment":"x" }}}"#,
            "\n",
            r#"{"request":{"style":{"ruby\u002ealignment":"x","kinsoku.level":"strict"}}}"#,
            "\n",
            r#"{"request":{"style":{"profile":"jlreq-2020"}},"expected":{"style":{"decoy":"x"}}}"#
        );
        assert_eq!(suite_questions(suite), 2);
    }

    /// The small readers the facts are derived with.
    #[test]
    fn the_facts_are_read_from_their_carriers() {
        assert_eq!(tsv_rows("# comment\n\nheader\ta\none\t1\ntwo\t2\n"), 2);
        let ledger = ledger_tables("[[owned]]\n[[owned]] # again\n[[editorial]]\n# [[deferred]]\n");
        assert_eq!(ledger.get("owned"), Some(&2));
        assert_eq!(ledger.get("editorial"), Some(&1));
        assert_eq!(ledger.get("deferred"), None);
        let suite = concat!(
            r#"{"id":"a","request":{"style":{"profile":"jlreq-2020","ruby.alignment":"x"}}}"#,
            "\n",
            r#"{"id":"b","request":{"style":{"kinsoku.level":"strict","ruby.alignment":"y"}}}"#,
            "\n"
        );
        assert_eq!(
            suite_questions(suite),
            2,
            "a question two cases state is one question"
        );
        let facts = fixture_facts();
        assert_eq!(facts.engine_of("engines/ocaml/lib/style.ml"), Some("ocaml"));
        assert_eq!(facts.engine_of("engines/haskell/lib/Style.hs"), None);
        assert_eq!(facts.engine_of("engines/census-all.sh"), None);
        assert_eq!(facts.engine_of("docs/a.md"), None);
    }

    struct CheckoutSources {
        tables: Vec<(String, String)>,
        dune: String,
        racket: String,
        readme: &'static str,
        generated: &'static str,
        ocaml_manifest: String,
        racket_manifest: String,
    }

    fn checkout_sources() -> CheckoutSources {
        let tables: Vec<(String, String)> = (1..=6)
            .map(|table| {
                (
                    format!("crates/jlreq-core/src/generated/table{table}.rs"),
                    format!("//! - Source: `spec/captured/table{table}.en.tsv`\n"),
                )
            })
            .collect();
        let dune = (1..=6)
            .map(|table| format!("  %{{project_root}}/spec/captured/table{table}.ja.tsv\n"))
            .collect::<Vec<_>>()
            .concat();
        let racket = (1..=6)
            .map(|table| format!("(embed-file \"../../spec/captured/table{table}.en.tsv\")\n"))
            .collect::<Vec<_>>()
            .concat();
        let readme = "This engine reads the English ones.\n\n\
             | M | Subject | Cases | Cumulative |\n| --- | --- | ---: | ---: |\n\
             | M1 | x | 2 | 2 |\n| M2 | x | 1 | 3 |\n\n\
             | Census | Cases |\n| --- | ---: |\n| `spacing` | 10 |\n";
        let generated = "| M | Subject | Cases | Cumulative |\n| --- | --- | ---: | ---: |\n| M1 | x | 2 | 2 |\n";
        let manifest = |name: &str, label: &str, reads: &str, site: &str, other: &str| {
            format!(
                "name = \"{name}\"\nlabel = \"{label}\"\nlanguage = \"{label}\"\nreads = \"{reads}\"\n\
                 reads_site = \"{site}\"\ncross_checks = []\ncross_check_site = \"{site}\"\n\
                 toolchain = \"{name}\"\nbuild = \"{name}-build\"\ntest = \"{name}-test\"\n\
                 gate = \"{name}-gate\"\ncensus = \"census-{name}\"\nexecutable = \"{other}\"\n\
                 verification_stage = \"local-check\"\n"
            )
        };
        let ocaml_manifest = manifest(
            "ocaml",
            "OCaml",
            "ja",
            "engines/ocaml/lib/specdata/dune",
            "o.exe",
        );
        let racket_manifest =
            manifest("racket", "Racket", "en", "engines/racket/specdata.rkt", "r");
        CheckoutSources {
            tables,
            dune,
            racket,
            readme,
            generated,
            ocaml_manifest,
            racket_manifest,
        }
    }

    fn whole_checkout() -> (Vec<String>, impl FnMut(&str) -> io::Result<String> + use<>) {
        let CheckoutSources {
            tables,
            dune,
            racket,
            readme,
            generated,
            ocaml_manifest,
            racket_manifest,
        } = checkout_sources();
        let mut files: Vec<(&str, &str)> = vec![
            ("CHANGELOG.md", "Among the 9 questions, archival.\n"),
            (engines::GENERATED, generated),
            ("engines/ocaml/engine.toml", &ocaml_manifest),
            ("engines/racket/engine.toml", &racket_manifest),
            (
                PROTOCOL_SUITE,
                concat!(
                    r#"{"id":"a","request":{"style":{"profile":"jlreq-2020","ruby.alignment":"x"}}}"#,
                    "\n",
                    r#"{"id":"b","request":{"style":{"kinsoku.level":"strict"}}}"#,
                    "\n",
                    r#"{"id":"c","request":{}}"#,
                    "\n"
                ),
            ),
            (
                "docs/adr/0001-a.md",
                "# ADR-0001: a\n\n- Status: accepted\n\n## Decision\n\n`docs/gone.toml` and `spec/derived/rules.tsv`.\n",
            ),
            (
                RULE_LEDGER,
                "[[owned]]\nwhy = \"beyond the 4 inventoried settings\"\n[[owned]]\n[[editorial]]\n[[non-observable]]\n",
            ),
            (
                CENSUS_SUMMARY,
                "| Census | Cases |\n| --- | ---: |\n| `spacing` | 10 |\n| `policy` | 5 |\n| **Total** | **15** |\n",
            ),
            ("engines/ocaml/README.md", readme),
            ("engines/ocaml/lib/specdata/dune", &dune),
            ("engines/ocaml/milestones/M1.ids", "a\nb\n"),
            ("engines/ocaml/milestones/M2.ids", "c\n"),
            ("engines/ocaml/milestones/CURRENT", "2\n"),
            ("engines/racket/specdata.rkt", &racket),
            ("engines/racket/milestones/M1.ids", "a\nb\n"),
            ("engines/racket/milestones/M2.ids", "c\n"),
            ("engines/racket/milestones/CURRENT", "2\n"),
            (
                POLICY_QUESTIONS,
                "name\tanswer\nquestion.one\tx\nquestion.two\ty\nquestion.three\tz\n",
            ),
            (RULE_INVENTORY, "address\ttitle\n1\ta\n2\tb\n3\tc\n4\td\n"),
            (
                "xtask/src/a.rs",
                "//! Among the 4 questions one is open.\nconst X: &str = \"among the 4 questions\";\n",
            ),
            (THIS_FILE, "// Among the 9 questions.\n"),
            (
                "spec/snapshot/index.html",
                "<p>Among the 9 questions.</p>\n",
            ),
        ];
        files.extend(
            tables
                .iter()
                .map(|(path, source)| (path.as_str(), source.as_str())),
        );
        fixture_checkout(&files)
    }

    /// A whole fixture checkout, derived and read the way the gate reads the real one.
    ///
    /// Every carrier is small enough to count by eye, and every kind of file holds one wrong figure: a Markdown sentence, a milestone table and a census table, a ledger's `why`, and a Rust comment beside a string literal that is not prose.
    #[test]
    fn a_checkout_is_derived_and_read_whole() {
        let (mut tracked, read) = whole_checkout();

        tracked.push("fuzz/corpus/basic".to_owned());
        tracked.sort();

        let inspection = inspect(&tracked, read, |_| Ok(BTreeSet::new()))
            .expect("every carrier is in the fixture");
        let found: Vec<&str> = inspection
            .paths
            .violations
            .iter()
            .map(String::as_str)
            .collect();
        let expected = [
            "docs/conformance-deferrals.toml:2: says `4` where `the {questions} inventoried settings` states policy questions; spec/derived/questions.tsv states three",
            "engines/ocaml/README.md:1: says `english` where `this engine reads the {locale.this} ones` states the transcription the OCaml engine reads; engines/ocaml/lib/specdata/dune states ja",
            "xtask/src/a.rs:1: says `4` where `among the {questions} questions` states policy questions; spec/derived/questions.tsv states three",
            "engines/ocaml/README.md:3: restates a milestone table; docs/generated/engines.md is written from each engine's .ids files and held to them, so link it instead",
            "engines/ocaml/README.md: a census table has no row for `policy`, which docs/generated/conformance-summary.md tabulates",
            "docs/adr/0001-a.md:7: names `docs/gone.toml`, which is not in the tree; correct the path, or list it in a `- Not built:` or `- Retired:` bullet of the header if the document describes something that does not exist",
        ];
        assert_eq!(found, expected, "{found:#?}");
        assert_eq!(
            (
                inspection.facts,
                inspection.markdown,
                inspection.data,
                inspection.sources
            ),
            (12, 4, 12, 9),
            "nine counts and three locales; the archival log, this file, the upstream snapshot and the unreadable file are not read"
        );
        assert_eq!(
            (
                inspection.tables,
                inspection.census_tables,
                inspection.paths.documents,
                inspection.paths.named
            ),
            (3, 1, 1, 2),
            "the generated file's milestone table is not read for a restatement, and is not a census table either"
        );
    }

    /// The tree, held whole: the gate this module is.
    #[test]
    fn every_fact_the_tree_restates_is_the_fact_it_derives() {
        let violations = run(&[]).expect("the facts gate runs");
        assert_eq!(violations, Vec::<String>::new());
    }

    #[test]
    fn the_gate_takes_no_arguments() {
        run(&["--bless".to_owned()]).unwrap_err();
    }
}
