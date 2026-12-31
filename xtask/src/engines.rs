// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The reference engines, read from the manifests that describe them, and the `engines` gate that writes `docs/generated/engines.md` from them.
//!
//! Every directory under `engines/` is one engine, and its `engine.toml` states what it is: how a sentence names it, which transcription of Appendices B through E it is built from and which ones its tests compare against that one, the recipes that build, test, gate and census it, where its executable lands, and the first verification stage that requires it.
//! The gates and recipes that enumerate the engines derive the list from those files rather than keeping one.
//! `repository` holds each manifest to the `Justfile`, the workflow and the build, `facts` reads each engine's transcription and milestones through it, and `just census-all` compares the engines `--census-args` names.
//! So another engine joins by adding its directory, and no gate has to be told about it.
//!
//! A manifest is one `key = "value"` or `key = ["value", ...]` to a line, with `#` comment lines and blank lines, and nothing else.
//! That is narrower than TOML on purpose: the `Justfile` reads single values with `sed`, and a manifest this module accepts is one `sed` reads the same way.
//!
//! Run bare, the gate writes the generated file, and with `--check` it fails when that file is stale.
//! The file lists every engine, which transcription each one reads and cross-checks, each engine's milestones, and the figures from `spec/` that every engine's startup census checks its tables against.
//! With `--census-args FILE` it writes the selection for `xtask census-all`.
//! Each line gives the build recipe, the engine label, and the executable path.
//! The Rust sample comes first, followed by every engine whose `milestones/CURRENT` covers the whole suite.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use crate::repository;
use crate::shared::{self, Gate};

pub(crate) mod commands;
#[cfg(kani)]
mod kani_laws;
pub(crate) mod suite;
use crate::write;

const LOCALE_COUNT: usize = 2;
const MIN_CENSUS_COMMANDS: usize = 2;
const CAPTURED_ROW_CLASS_FIELD: usize = 2;
const CAPTURED_COLUMN_CLASS_FIELD: usize = 3;
const LAST_CAPTURED_TABLE: usize = 6;
const APPENDIX_ENGLISH_REMARK_FIELD: usize = 2;
const APPENDIX_JAPANESE_REMARK_FIELD: usize = 3;

/// Invalid engine metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EngineError(String);

#[cfg(test)]
impl EngineError {
    /// Whether the message contains `text`.
    fn contains(&self, text: &str) -> bool {
        self.0.contains(text)
    }
}

impl From<String> for EngineError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for EngineError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for EngineError {}

/// The generated description of every engine.
pub(crate) const GENERATED: &str = "docs/generated/engines.md";

/// The file an engine's directory describes it in.
const MANIFEST: &str = "engine.toml";

/// The `engines` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: "engines",
    purpose: concat!(
        "every directory under engines/ is an engine its engine.toml describes, and ",
        "docs/generated/engines.md is what the manifests, the milestone files and spec/ state"
    ),
    reference: GENERATED,
    run,
};

/// What one invocation of the gate is asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Mode {
    /// Write the generated file.
    Write,
    /// Fail when the generated file is not the one `Write` would write.
    Check,
    /// Write the engines the census compares to this file.
    CensusArguments(String),
}

/// Read the arguments the gate was given.
fn mode(arguments: &[String]) -> io::Result<Mode> {
    match arguments {
        [] => Ok(Mode::Write),
        [flag] if flag == "--check" => Ok(Mode::Check),
        [flag, file] if flag == "--census-args" => Ok(Mode::CensusArguments(file.clone())),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "usage: engines [--check | --census-args FILE]; got `{}`",
                arguments.join(" ")
            ),
        )),
    }
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let mode = mode(arguments)?;
    let root = shared::workspace_root()?;
    let tracked: Vec<String> = repository::tracked_files(&root)?
        .iter()
        .map(|file| shared::repository_path(file, &root))
        .collect::<io::Result<_>>()?;
    let mut read = |relative: &str| fs::read_to_string(root.join(relative));
    let (manifests, milestones, problems) = read_engines(&tracked, &mut read)?;
    if !problems.is_empty() {
        return Ok(problems);
    }
    let check = mode == Mode::Check;
    match mode {
        Mode::CensusArguments(file) => match census_lines(&manifests, &milestones) {
            Ok(lines) => {
                write::file(
                    Path::new(&file),
                    format!("{}\n", lines.join("\n")).as_bytes(),
                )?;
                println!(
                    "engines: wrote the {count} engine(s) the census compares to {file}",
                    count = lines.len()
                );
                Ok(Vec::new())
            },
            Err(problem) => Ok(vec![problem.to_string()]),
        },
        Mode::Write | Mode::Check => {
            let rendered = render(&manifests, &milestones, &startup_figures(&mut read)?);
            if !check {
                write::file(&root.join(GENERATED), rendered.as_bytes())?;
                println!("engines: wrote {GENERATED}");
                return Ok(Vec::new());
            }
            let committed = match read(GENERATED) {
                Ok(committed) => committed,
                Err(_) => String::new(),
            };
            println!(
                "engines: read {count} manifest(s) and compared {GENERATED} with what they state",
                count = manifests.len()
            );
            Ok(stale(&committed, &rendered))
        },
    }
}

/// The finding when the committed file is not the one the tree derives.
fn stale(committed: &str, rendered: &str) -> Vec<String> {
    if committed == rendered {
        return Vec::new();
    }
    let common = committed
        .lines()
        .zip(rendered.lines())
        .take_while(|(a, b)| a == b)
        .count();
    let Some(line) = common.checked_add(1) else {
        return vec![format!("{GENERATED}: line number overflow")];
    };
    vec![format!(
        "{GENERATED}:{line}: is not what the manifests, the milestone files and spec/ state; \
         run `just engines` and commit the result"
    )]
}

/// Every engine the tree holds, with its milestones, and everything that kept one from being read.
type Discovered = (Vec<Manifest>, BTreeMap<String, Milestones>, Vec<String>);

/// Read the manifests and shared lists, then select each engine's supported cases.
fn read_engines(
    tracked: &[String],
    mut read: impl FnMut(&str) -> io::Result<String>,
) -> io::Result<Discovered> {
    let (manifests, mut problems) = discover(tracked, &mut read)?;
    let mut partitions = BTreeMap::new();
    let lists = match milestone_lists(tracked, &mut read)? {
        Ok(lists) => lists,
        Err(problem) => {
            problems.push(problem.to_string());
            return Ok((manifests, partitions, problems));
        },
    };
    for manifest in &manifests {
        match lists.select(&manifest.name, &mut read)? {
            Ok(found) => {
                partitions.insert(manifest.name.clone(), found);
            },
            Err(problem) => problems.push(problem.to_string()),
        }
    }
    Ok((manifests, partitions, problems))
}

/// Which rendering of the hand-keyed matrices an engine reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Locale {
    /// `spec/captured/table*.en.tsv`.
    English,
    /// `spec/captured/table*.ja.tsv`.
    Japanese,
}

impl Locale {
    unit_variants!(pub(crate) const ALL: LOCALE_COUNT = [English, Japanese]);

    /// The locale a file name or a sentence writes, if it writes one.
    pub(crate) fn read(token: &str) -> Option<Self> {
        match token {
            "en" | "english" => Some(Self::English),
            "ja" | "japanese" => Some(Self::Japanese),
            _ => None,
        }
    }

    /// The locale a manifest names by its code, and nothing else.
    fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|locale| locale.code() == code)
    }

    /// The name the transcription's file name carries.
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Japanese => "ja",
        }
    }
}

/// What every line that selects one of the six captured tables names, up to the table number.
const CAPTURED: &str = "spec/captured/table";

/// The Rust sample engine, which is not under `engines/` and so has no manifest.
///
/// It is the census's reference, and the one engine whose transcription is fixed by the design rather than chosen: the tables of `crates/jlreq-core/src/generated/` are generated from the English one.
#[derive(Debug)]
pub(crate) struct Sample {
    /// How a sentence and the census summary name it.
    pub(crate) label: &'static str,
    /// Where `cargo build -p jlreq-conformance --bins` leaves it.
    pub(crate) executable: &'static str,
    /// The recipe that builds it.
    pub(crate) build: &'static str,
    /// The generated tables, whose `Source:` lines name the transcription they were generated from.
    pub(crate) files: [&'static str; 6],
    /// The transcription the design has it read.
    pub(crate) reads: Locale,
}

/// The Rust sample engine.
pub(crate) const SAMPLE: Sample = Sample {
    label: "Rust",
    executable: "target/debug/jlreq-sample-engine",
    build: "_sample-engine",
    files: [
        "crates/jlreq-core/src/generated/table1.rs",
        "crates/jlreq-core/src/generated/table2.rs",
        "crates/jlreq-core/src/generated/table3.rs",
        "crates/jlreq-core/src/generated/table4.rs",
        "crates/jlreq-core/src/generated/table5.rs",
        "crates/jlreq-core/src/generated/table6.rs",
    ],
    reads: Locale::English,
};

impl Sample {
    /// The transcription the generated tables state they were generated from.
    pub(crate) fn locale(
        &self,
        mut read: impl FnMut(&str) -> io::Result<String>,
    ) -> io::Result<Result<Locale, EngineError>> {
        let mut sources = Vec::new();
        for file in self.files {
            sources.push((file.to_owned(), read(file)?));
        }
        Ok(transcription_locale(&sources, CAPTURED))
    }
}

/// The transcription a build file embeds: the one every captured table its code names is in.
///
/// Its comments are left out, because a build file that explains itself names the other transcription as often as its own.
pub(crate) fn site_locale(site: &str, source: &str) -> Result<Locale, EngineError> {
    let code = source
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            !["#", ";", "//", "--", "(*"]
                .iter()
                .any(|marker| trimmed.starts_with(marker))
        })
        .collect::<Vec<_>>()
        .join("\n");
    transcription_locale(&[(site.to_owned(), code)], CAPTURED)
}

/// The one locale every captured table a reader selects is in.
///
/// All six tables, and every one of them in the same rendering: an engine reading Table 1 in English and Table 6 in Japanese is not one that "reads the English transcription", and nothing a sentence says about it could be true.
pub(crate) fn transcription_locale(
    sources: &[(String, String)],
    marker: &str,
) -> Result<Locale, EngineError> {
    let mut tables: BTreeMap<char, BTreeSet<&'static str>> = BTreeMap::new();
    let names: Vec<&str> = sources.iter().map(|(name, _)| name.as_str()).collect();
    let names = names.join(", ");
    for (_, source) in sources {
        for line in source.lines() {
            let Some((_, rest)) = line.split_once(marker) else {
                continue;
            };
            let mut characters = rest.chars();
            let Some(table) = characters.next() else {
                continue;
            };
            let after_table = characters.as_str();
            let Some(locale) = after_table
                .strip_prefix('.')
                .and_then(|stem| stem.split_once(".tsv"))
                .and_then(|(locale, _)| Locale::read(locale))
            else {
                return Err(format!(
                    "{names}: `{line}` selects a captured table in no locale this gate reads",
                    line = line.trim()
                )
                .into());
            };
            tables.entry(table).or_default().insert(locale.code());
        }
    }
    let expected: BTreeSet<char> = ('1'..='6').collect();
    let found: BTreeSet<char> = tables.keys().copied().collect();
    if found != expected {
        return Err(format!(
            "{names}: selects captured tables {found:?}; an engine reads all six, Tables 1 \
             through 6"
        )
        .into());
    }
    let locales: BTreeSet<&str> = tables.values().flatten().copied().collect();
    match locales.iter().copied().collect::<Vec<_>>().as_slice() {
        [single] => Ok(Locale::read(single).ok_or_else(|| format!("{names}: reads `{single}`"))?),
        several => Err(format!(
            "{names}: reads the captured tables in {several:?}; a sentence can state one \
             transcription an engine reads, and this engine reads more than one"
        )
        .into()),
    }
}

/// One engine, as its manifest states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Manifest {
    /// The directory under `engines/` the engine is in, which is how recipes and keys name it.
    pub(crate) name: String,
    /// How a sentence names the engine, and the label of its column in the census summary.
    pub(crate) label: String,
    /// The language it is written in.
    pub(crate) language: String,
    /// The transcription it is built from.
    pub(crate) reads: Locale,
    /// The build file that selects that transcription.
    pub(crate) reads_site: String,
    /// The other transcriptions its tests compare the one it reads against.
    pub(crate) cross_checks: Vec<Locale>,
    /// The build file that embeds them.
    pub(crate) cross_check_site: String,
    /// The command whose absence makes `just conform-engines` skip the engine.
    pub(crate) toolchain: String,
    /// The recipe that builds the engine.
    pub(crate) build: String,
    /// The recipe that builds it and runs its own unit tests.
    pub(crate) test: String,
    /// The recipe that runs the cumulative suite `milestones/CURRENT` claims.
    pub(crate) gate: String,
    /// The recipe that runs one census against it.
    pub(crate) census: String,
    /// Where the build leaves the executable, from the repository root.
    pub(crate) executable: String,
    /// The first required recipe that runs the gate.
    pub(crate) verification_stage: String,
}

impl Manifest {
    /// Every recipe the manifest names, with what it is for.
    pub(crate) fn recipes(&self) -> [(&'static str, &str); 4] {
        [
            ("build", &self.build),
            ("test", &self.test),
            ("gate", &self.gate),
            ("census", &self.census),
        ]
    }
}

/// Every key a manifest states, and no other.
const KEYS: [&str; 14] = [
    "name",
    "label",
    "language",
    "reads",
    "reads_site",
    "cross_checks",
    "cross_check_site",
    "toolchain",
    "build",
    "test",
    "gate",
    "census",
    "executable",
    "verification_stage",
];

/// The fields that must fit into one unquoted command argument.
const SHELL_FIELDS: [&str; 8] = [
    "toolchain",
    "build",
    "test",
    "gate",
    "census",
    "executable",
    "reads_site",
    "cross_check_site",
];

/// The one key whose value is a list.
const LIST_KEY: &str = "cross_checks";

/// What a manifest line states.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    /// `"value"`.
    Text(String),
    /// `["value", ...]`.
    List(Vec<String>),
}

/// A quoted value, when it is one `sed` reads as itself: no quote and no backslash inside it.
fn quoted(value: &str) -> Option<String> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.is_empty() && !inner.contains(['"', '\\'])).then(|| inner.to_owned())
}

/// A list of quoted values on one line, `[]` included.
fn listed(value: &str) -> Option<Vec<String>> {
    let inner = value.strip_prefix('[')?.strip_suffix(']')?;
    if inner.is_empty() {
        return Some(Vec::new());
    }
    inner.split(", ").map(quoted).collect()
}

/// Read every line of a manifest into the value it states.
fn entries(relative: &str, source: &str) -> Result<BTreeMap<String, Value>, Vec<String>> {
    let mut entries = BTreeMap::new();
    let mut problems = Vec::new();
    for (number, line) in (1_usize..).zip(source.lines()) {
        let at = format!("{relative}:{number}");
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(" = ").filter(|(key, _)| {
            !key.is_empty()
                && key
                    .chars()
                    .all(|character| character.is_ascii_lowercase() || character == '_')
        }) else {
            problems.push(format!(
                "{at}: `{line}` is not `key = value`; a manifest is one to a line and nothing else"
            ));
            continue;
        };
        if !KEYS.contains(&key) {
            problems.push(format!(
                "{at}: `{key}` is no key a manifest states; the keys are {keys}",
                keys = KEYS.join(", ")
            ));
            continue;
        }
        let value = if key == LIST_KEY {
            listed(value).map(Value::List)
        } else {
            quoted(value).map(Value::Text)
        };
        let Some(value) = value else {
            problems.push(format!(
                "{at}: `{key}` is not {shape} on this line, with no quote or backslash inside a value",
                shape = if key == LIST_KEY {
                    "a list of quoted values"
                } else {
                    "one quoted value"
                }
            ));
            continue;
        };
        if entries.insert(key.to_owned(), value).is_some() {
            problems.push(format!("{at}: states `{key}` a second time"));
        }
    }
    for key in KEYS {
        if !entries.contains_key(key) {
            problems.push(format!("{relative}: states no `{key}`"));
        }
    }
    if problems.is_empty() {
        Ok(entries)
    } else {
        Err(problems)
    }
}

/// Whether a value can stand as one word of a shell command: a recipe, a command, a path.
fn is_word(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_./".contains(character))
}

fn valid_argument(key: &str, value: &str) -> bool {
    if !is_word(value) || value.starts_with('-') {
        return false;
    }
    if matches!(key, "executable" | "reads_site" | "cross_check_site") {
        return value
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."));
    }
    !value.contains('/') && !matches!(value, "." | "..")
}

/// Read one manifest, and hold what it states to the directory it is in and the tree around it.
fn manifest(
    relative: &str,
    directory: &str,
    source: &str,
    tracked: &BTreeSet<&str>,
) -> Result<Manifest, Vec<String>> {
    let entries = entries(relative, source)?;
    let mut problems = Vec::new();
    let text = |key: &str| match entries.get(key) {
        Some(Value::Text(value)) => value.clone(),
        _ => String::new(),
    };
    let name = text("name");
    if name != directory {
        problems.push(format!(
            "{relative}: names the engine `{name}`, and its directory is `engines/{directory}/`; \
             the directory is the name"
        ));
    }
    let label = text("label");
    if !label
        .chars()
        .all(|character| character.is_ascii_alphanumeric())
    {
        problems.push(format!(
            "{relative}: labels the engine `{label}`; a label is letters and digits, because the \
             census names its files and its summary columns by it"
        ));
    }
    let reads = Locale::from_code(&text("reads"));
    if reads.is_none() {
        problems.push(format!(
            "{relative}: reads `{code}`, which is neither `en` nor `ja`",
            code = text("reads")
        ));
    }
    let cross_checks = cross_check_locales(&entries, reads, relative, &mut problems);
    for key in SHELL_FIELDS {
        let value = text(key);
        if !valid_argument(key, &value) {
            problems.push(format!(
                "{relative}: `{key}` is `{value}`; expected a command name or a path inside the repository"
            ));
        }
    }
    let verification_stage = text("verification_stage");
    if !matches!(verification_stage.as_str(), "ci" | "local-check") {
        problems.push(format!(
            "{relative}: verification_stage must be ci or local-check"
        ));
    }
    for key in ["reads_site", "cross_check_site"] {
        let site = text(key);
        if !tracked.contains(site.as_str()) {
            problems.push(format!(
                "{relative}: `{key}` names `{site}`, which is not a file of the tree"
            ));
        }
    }
    let (Some(reads), true) = (reads, problems.is_empty()) else {
        return Err(problems);
    };
    Ok(Manifest {
        name,
        label,
        language: text("language"),
        reads,
        reads_site: text("reads_site"),
        cross_checks,
        cross_check_site: text("cross_check_site"),
        toolchain: text("toolchain"),
        build: text("build"),
        test: text("test"),
        gate: text("gate"),
        census: text("census"),
        executable: text("executable"),
        verification_stage,
    })
}

fn cross_check_locales(
    entries: &BTreeMap<String, Value>,
    reads: Option<Locale>,
    relative: &str,
    problems: &mut Vec<String>,
) -> Vec<Locale> {
    let mut cross_checks = Vec::new();
    if let Some(Value::List(codes)) = entries.get(LIST_KEY) {
        for code in codes {
            match Locale::from_code(code) {
                Some(locale) if Some(locale) == reads => problems.push(format!(
                    "{relative}: cross-checks `{code}`, the transcription it reads; a cross-check \
                     compares the one it reads against another"
                )),
                Some(locale) if cross_checks.contains(&locale) => {
                    problems.push(format!("{relative}: cross-checks `{code}` twice"));
                },
                Some(locale) => cross_checks.push(locale),
                None => problems.push(format!(
                    "{relative}: cross-checks `{code}`, which is neither `en` nor `ja`"
                )),
            }
        }
    }
    cross_checks
}

/// Every engine the tree holds, one to a directory under `engines/`, and everything that kept a manifest from being read.
///
/// `read` reads one tracked file: the checkout's in a gate, a fixture's in a test.
pub(crate) fn discover(
    tracked: &[String],
    mut read: impl FnMut(&str) -> io::Result<String>,
) -> io::Result<(Vec<Manifest>, Vec<String>)> {
    let names = tracked
        .iter()
        .map(|path| shared::repository_path(Path::new(path), Path::new("")))
        .collect::<io::Result<Vec<_>>>()?;
    let files: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let directories: BTreeSet<&str> = files
        .iter()
        .filter_map(|path| path.strip_prefix("engines/"))
        .filter_map(|rest| rest.split_once('/'))
        .map(|(name, _)| name)
        .collect();
    let mut manifests: Vec<Manifest> = Vec::new();
    let mut problems = Vec::new();
    for directory in directories {
        let relative = format!("engines/{directory}/{MANIFEST}");
        if !files.contains(relative.as_str()) {
            problems.push(format!(
                "engines/{directory}/ holds no {MANIFEST}; every directory under engines/ is an \
                 engine, and states what it is there"
            ));
            continue;
        }
        match manifest(&relative, directory, &read(&relative)?, &files) {
            Ok(found) => {
                let clash = manifests
                    .iter()
                    .find(|other| other.label.eq_ignore_ascii_case(&found.label));
                if let Some(other) = clash {
                    problems.push(format!(
                        "{relative}: labels the engine `{label}`, as engines/{other}/{MANIFEST} \
                         labels its own; the census tells engines apart by their labels",
                        label = found.label,
                        other = other.name
                    ));
                }
                manifests.push(found);
            },
            Err(found) => problems.extend(found),
        }
    }
    if manifests.is_empty() && problems.is_empty() {
        problems.push(
            "engines/ holds no engine; the census and the reference-engine gates have nothing to \
             hold"
                .to_owned(),
        );
    }
    Ok((manifests, problems))
}

/// What one engine's `milestones/` directory states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Milestones {
    /// How many cases each of `M1.ids` onward lists, in order.
    pub(crate) counts: Vec<u64>,
    /// The milestone `CURRENT` claims.
    pub(crate) current: usize,
}

impl Milestones {
    /// How many cases the cumulative suite `M1..Mn` holds.
    pub(crate) fn through(&self, milestone: usize) -> u128 {
        self.counts
            .iter()
            .take(milestone)
            .copied()
            .map(u128::from)
            .sum()
    }

    /// Whether `CURRENT` claims the last milestone, and with it the whole suite.
    const fn complete(&self) -> bool {
        self.current == self.counts.len()
    }
}

pub(crate) fn milestone_entries(source: &str) -> impl Iterator<Item = &str> {
    source
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim())
        .filter(|line| !line.is_empty())
}

/// How many cases one milestone file lists.
pub(crate) fn ids_count(source: &str) -> usize {
    milestone_entries(source).count()
}

/// The milestone a `CURRENT` file claims.
fn current_milestone(source: &str) -> Option<usize> {
    let mut entries = milestone_entries(source);
    let number = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    match number.parse() {
        Ok(milestone) => Some(milestone),
        Err(_) => None,
    }
}

/// The contents of the numbered milestone files in order.
pub(crate) struct MilestoneLists {
    pub(crate) sources: Vec<String>,
}

impl MilestoneLists {
    pub(crate) fn select(
        &self,
        engine: &str,
        mut read: impl FnMut(&str) -> io::Result<String>,
    ) -> io::Result<Result<Milestones, EngineError>> {
        let path = format!("engines/{engine}/milestones/CURRENT");
        let Some(current) = current_milestone(&read(&path)?) else {
            return Ok(Err(format!("{path} names no milestone").into()));
        };
        let counts = self
            .sources
            .iter()
            .map(|source| u64::try_from(ids_count(source)).map_err(io::Error::other))
            .collect::<io::Result<_>>()?;
        Ok(Ok(Milestones { counts, current }))
    }
}

pub(crate) const MILESTONES: &str = "crates/jlreq-conformance/milestones";

fn milestone_number(name: &str) -> Option<usize> {
    let digits = name.strip_prefix('M')?.strip_suffix(".ids")?;
    let Ok(number) = digits.parse::<usize>() else {
        return None;
    };
    (number > 0 && number.to_string() == digits).then_some(number)
}

pub(crate) fn milestone_lists(
    tracked: &[String],
    mut read: impl FnMut(&str) -> io::Result<String>,
) -> io::Result<Result<MilestoneLists, EngineError>> {
    let directory = format!("{MILESTONES}/");
    let mut numbered: BTreeMap<usize, String> = BTreeMap::new();
    for path in tracked.iter().filter(|path| {
        Path::new(path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("ids"))
    }) {
        if path.starts_with("engines/") && path.contains("/milestones/") {
            return Ok(Err(format!("{path} belongs in {MILESTONES}").into()));
        }
        let Some(name) = path.strip_prefix(&directory) else {
            continue;
        };
        let Some(number) = milestone_number(name) else {
            return Ok(Err(format!(
                "{path} must use M1.ids, M2.ids, or a later number"
            )
            .into()));
        };
        numbered.insert(number, path.clone());
    }
    if numbered.is_empty() {
        return Ok(Err(format!("{directory} holds no M<n>.ids file").into()));
    }
    let mut sources = Vec::new();
    for (expected, (number, path)) in (1_usize..).zip(&numbered) {
        if *number != expected {
            return Ok(Err(format!(
                "{directory}: the milestone files skip M{expected}; the partition is M1 \
                 onward with no gap"
            )
            .into()));
        }
        sources.push(read(path)?);
    }
    Ok(Ok(MilestoneLists { sources }))
}

/// Each `RECIPE LABEL=EXECUTABLE` line tells the census which engine to build and compare.
/// The sample comes first so the columns for the Rust comparisons stay together.
fn census_lines(
    manifests: &[Manifest],
    milestones: &BTreeMap<String, Milestones>,
) -> Result<Vec<String>, EngineError> {
    let mut lines = vec![format!(
        "{build} {label}={executable}",
        build = SAMPLE.build,
        label = SAMPLE.label,
        executable = SAMPLE.executable
    )];
    for manifest in manifests {
        if milestones
            .get(&manifest.name)
            .is_some_and(Milestones::complete)
        {
            lines.push(format!(
                "{test} {label}={executable}",
                test = manifest.test,
                label = manifest.label,
                executable = manifest.executable
            ));
        }
    }
    if lines.len() < MIN_CENSUS_COMMANDS {
        return Err(
            "no engine's milestones/CURRENT claims the whole suite, so the census has no engine \
             to compare the sample engine with"
                .into(),
        );
    }
    Ok(lines)
}

/// One row of the startup figures: what it is of, and what `spec/` states.
type Figure = (String, String);

/// Every record of a table under `spec/`: each line that is not a comment, a blank or the header, split at its tabs.
fn records(source: &str) -> Vec<Vec<&str>> {
    source
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .skip(1)
        .map(|line| line.split('\t').collect())
        .collect()
}

/// The field at `index` of a record, or nothing when the record is shorter.
fn field<'r>(record: &[&'r str], index: usize) -> &'r str {
    record.get(index).copied().unwrap_or_default()
}

/// Items joined the way a sentence lists them: `a`, `a and b`, `a, b and c`.
fn listing(items: &[String]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The class numbers of `cl-NN` names, written as the runs they make: `cl-01 to cl-16 and cl-19 to cl-30`.
fn class_runs(classes: &BTreeSet<&str>) -> String {
    let numbers: Vec<u32> = classes
        .iter()
        .filter_map(|class| match class.strip_prefix("cl-")?.parse() {
            Ok(number) => Some(number),
            Err(_) => None,
        })
        .collect();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for number in numbers {
        match runs.last_mut() {
            Some((_, end)) if end.checked_add(1) == Some(number) => *end = number,
            _ => runs.push((number, number)),
        }
    }
    let written: Vec<String> = runs
        .iter()
        .map(|(start, end)| {
            if start == end {
                format!("cl-{start:02}")
            } else {
                format!("cl-{start:02} to cl-{end:02}")
            }
        })
        .collect();
    listing(&written)
}

/// The shape of one captured table: cells, the two axes' lengths, and whether the line edge is on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape {
    /// How many cells it states.
    cells: usize,
    /// How many entries its row axis has.
    rows: usize,
    /// How many entries its column axis has.
    columns: usize,
    /// Whether either axis holds the line edge.
    edge: bool,
}

impl Shape {
    /// The shape `source` states, and every entry of its two axes.
    fn of<'s>(source: &'s str, axes: &mut BTreeSet<&'s str>) -> Self {
        let records = records(source);
        let rows: BTreeSet<&str> = records
            .iter()
            .map(|record| field(record, CAPTURED_ROW_CLASS_FIELD))
            .collect();
        let columns: BTreeSet<&str> = records
            .iter()
            .map(|record| field(record, CAPTURED_COLUMN_CLASS_FIELD))
            .collect();
        axes.extend(rows.iter().chain(&columns).copied());
        Self {
            cells: records.len(),
            rows: rows.len(),
            columns: columns.len(),
            edge: rows
                .iter()
                .chain(&columns)
                .any(|entry| entry.starts_with("line-")),
        }
    }

    /// The shape, as the figure column states it.
    fn written(self, each: bool) -> String {
        format!(
            "{cells} cells{each}, {rows} by {columns}, {edge}",
            cells = self.cells,
            each = if each { " each" } else { "" },
            rows = self.rows,
            columns = self.columns,
            edge = if self.edge {
                "the line edge on the axes"
            } else {
                "no line edge"
            }
        )
    }
}

/// The figures every engine's startup census checks the tables it embedded against, derived from `spec/`.
fn startup_figures(mut read: impl FnMut(&str) -> io::Result<String>) -> io::Result<Vec<Figure>> {
    let mut figures: Vec<Figure> = Vec::new();
    let path = |name: &str| format!("`spec/derived/{name}`");

    figures.extend(appendix_startup_figures(&read(
        "spec/derived/appendix-a.tsv",
    )?));
    for (name, unit) in [
        ("folding.tsv", "rows"),
        ("ideographs.tsv", "ranges"),
        ("scripts.tsv", "ranges"),
    ] {
        let count = records(&read(&format!("spec/derived/{name}"))?).len();
        figures.push((path(name), format!("{count} {unit}")));
    }

    let sources: Vec<(usize, Locale, String)> = (1..=LAST_CAPTURED_TABLE)
        .flat_map(|table| Locale::ALL.map(|locale| (table, locale)))
        .map(|(table, locale)| {
            read(&format!("spec/captured/table{table}.{}.tsv", locale.code()))
                .map(|source| (table, locale, source))
        })
        .collect::<io::Result<_>>()?;
    let (shapes, axes) = matrix_startup_shapes(&sources);

    let classes = read("spec/derived/classes.tsv")?;
    let classes = records(&classes);
    let off_axis: Vec<String> = classes
        .iter()
        .map(|record| field(record, 0))
        .filter(|class| !axes.contains(class))
        .map(str::to_owned)
        .collect();
    figures.push((
        path("classes.tsv"),
        format!(
            "{count} classes; {placed}",
            count = classes.len(),
            placed = if off_axis.is_empty() {
                "every one on a matrix axis".to_owned()
            } else {
                format!("{} on no matrix axis", listing(&off_axis))
            }
        ),
    ));
    let questions = records(&read("spec/derived/questions.tsv")?).len();
    figures.push((path("questions.tsv"), format!("{questions} questions")));

    let mut grouped: Vec<(Vec<String>, Shape)> = Vec::new();
    for (table, shape) in shapes {
        match grouped.iter_mut().find(|(_, other)| *other == shape) {
            Some((tables, _)) => tables.push(table),
            None => grouped.push((vec![table], shape)),
        }
    }
    for (tables, shape) in grouped {
        let label = match tables.as_slice() {
            [one] => format!("Table {one}"),
            several => format!("Tables {}", several.join(", ")),
        };
        figures.push((
            format!("{label} (`spec/captured/`)"),
            shape.written(tables.len() > 1),
        ));
    }
    let edge = axes.iter().any(|entry| entry.starts_with("line-"));
    let on_axis: BTreeSet<&str> = axes
        .iter()
        .copied()
        .filter(|entry| entry.starts_with("cl-"))
        .collect();
    figures.push((
        "The matrix axes".to_owned(),
        format!(
            "{edge}{count} classes, {runs}",
            edge = if edge { "the line edge and " } else { "" },
            count = on_axis.len(),
            runs = class_runs(&on_axis)
        ),
    ));
    Ok(figures)
}

fn matrix_startup_shapes(
    sources: &[(usize, Locale, String)],
) -> (Vec<(String, Shape)>, BTreeSet<&str>) {
    let mut shapes = Vec::new();
    let mut axes: BTreeSet<&str> = BTreeSet::new();
    for pair in sources.chunks(Locale::ALL.len()) {
        let found: Vec<(usize, Locale, Shape)> = pair
            .iter()
            .map(|(table, locale, source)| (*table, *locale, Shape::of(source, &mut axes)))
            .collect();
        match found.as_slice() {
            [(table, _, first), (_, _, second)] if first == second => {
                shapes.push((format!("{table}"), *first));
            },
            _ => {
                shapes.extend(found.iter().map(|(table, locale, shape)| {
                    (format!("{table} in {}", locale.code()), *shape)
                }));
            },
        }
    }

    (shapes, axes)
}

fn appendix_startup_figures(appendix: &str) -> Vec<Figure> {
    let mut figures = Vec::new();
    let path = |name: &str| format!("`spec/derived/{name}`");
    let rows = records(appendix);
    let listings = shared::frequencies(
        rows.iter()
            .map(|record| (field(record, 0), field(record, 1))),
    );
    let keys: BTreeSet<&str> = rows.iter().map(|record| field(record, 1)).collect();
    let remarks: BTreeSet<(&str, &str)> = rows
        .iter()
        .map(|record| {
            (
                field(record, APPENDIX_ENGLISH_REMARK_FIELD),
                field(record, APPENDIX_JAPANESE_REMARK_FIELD),
            )
        })
        .collect();
    figures.push((
        path("appendix-a.tsv"),
        format!(
            "{rows} rows; {listings} distinct (class, key) listings; {keys} distinct keys; \
             {remarks} distinct (en, ja) Remarks pairs",
            rows = rows.len(),
            listings = listings.len(),
            keys = keys.len(),
            remarks = remarks.len()
        ),
    ));
    let twice: Vec<String> = listings
        .iter()
        .filter(|(_, count)| *count > 1)
        .map(|((class, key), _)| format!("`{class} {key}`"))
        .collect();
    figures.push((
        format!("{}, listed more than once", path("appendix-a.tsv")),
        if twice.is_empty() {
            "none".to_owned()
        } else {
            listing(&twice)
        },
    ));
    figures
}

/// The two SPDX tags the generated file opens with, and their values.
///
/// The tag names are joined when the file is written, because `reuse lint` reads every `SPDX-` tag it meets as a statement about the file it is reading, and these are not about this one.
const LICENSING: [(&str, &str); 2] = [
    ("FileCopyrightText", "2026 jlreq contributors"),
    ("License-Identifier", "MIT OR Apache-2.0"),
];

/// A table row, from its cells.
fn row(cells: &[&str]) -> String {
    format!("| {} |", cells.join(" | "))
}

fn milestone_lines(
    manifests: &[Manifest],
    milestones: &BTreeMap<String, Milestones>,
) -> Vec<String> {
    let mut lines = vec![
        String::new(),
        "## Milestones".to_owned(),
        String::new(),
        format!(
            "The [shared milestone lists](../../{MILESTONES}/) assign each case to one milestone."
        ),
        "Each engine's `milestones/CURRENT` file names the last milestone its gate runs."
            .to_owned(),
    ];
    for manifest in manifests {
        let Some(partition) = milestones.get(&manifest.name) else {
            continue;
        };
        lines.extend([
            String::new(),
            format!("### {}", manifest.label),
            String::new(),
            format!(
                "`engines/{name}/milestones/CURRENT` is {current}, so `just {gate}` runs M1 through M{current}.",
                name = manifest.name,
                current = partition.current,
                gate = manifest.gate
            ),
            String::new(),
            row(&["M", "Cases", "Cumulative", "Gate"]),
            row(&["---", "---:", "---:", "---"]),
        ]);
        for (milestone, count) in (1_usize..).zip(&partition.counts) {
            lines.push(row(&[
                &format!("M{milestone}"),
                &count.to_string(),
                &partition.through(milestone).to_string(),
                if milestone <= partition.current {
                    "held"
                } else {
                    "not yet"
                },
            ]));
        }
    }
    lines
}

/// The generated file, whole.
fn render(
    manifests: &[Manifest],
    milestones: &BTreeMap<String, Milestones>,
    figures: &[Figure],
) -> String {
    let mut lines: Vec<String> = LICENSING
        .iter()
        .map(|(tag, value)| format!("<!-- SPDX-{tag}: {value} -->"))
        .collect();
    lines.extend([
        "<!-- Generated by `cargo run -p xtask -- engines`; do not edit by hand. -->".to_owned(),
        "# Reference engines".to_owned(),
        String::new(),
        "Every directory under `engines/` is one reference engine, and its `engine.toml` states what it is.".to_owned(),
        "The gates and recipes read the engine manifests.".to_owned(),
        "`just engines` builds the inventory from the manifests, shared milestone lists, engine selections, and `spec/`.".to_owned(),
        "`just engines-check` fails when it is stale.".to_owned(),
        String::new(),
        row(&["Engine", "Language", "Directory", "Gate", "First required stage", "One census"]),
        row(&["---", "---", "---", "---", "---", "---"]),
    ]);
    for manifest in manifests {
        lines.push(row(&[
            &manifest.label,
            &manifest.language,
            &format!(
                "[`engines/{name}/`](../../engines/{name}/)",
                name = manifest.name
            ),
            &format!("`just {}`", manifest.gate),
            &format!("`{}`", manifest.verification_stage),
            &format!("`just {} <kind>`", manifest.census),
        ]));
    }

    lines.extend(transcription_lines(manifests));

    lines.extend(milestone_lines(manifests, milestones));

    lines.extend([
        String::new(),
        "## Startup figures".to_owned(),
        String::new(),
        "What `spec/` holds, which every engine's startup census checks the tables it embedded against before it answers a request.".to_owned(),
        String::new(),
        row(&["Source", "Figure"]),
        row(&["---", "---"]),
    ]);
    for (source, figure) in figures {
        lines.push(row(&[source, figure]));
    }
    format!("{}\n", lines.join("\n"))
}

fn transcription_lines(manifests: &[Manifest]) -> Vec<String> {
    let mut lines = Vec::new();
    lines.extend([
        String::new(),
        "## Transcriptions".to_owned(),
        String::new(),
        "Appendices B through E were transcribed twice, once from each locale's rendering.".to_owned(),
        "An engine is built from one transcription, and its tests may embed another and compare the two cell for cell.".to_owned(),
        String::new(),
    ]);
    let header: Vec<String> = core::iter::once("Engine".to_owned())
        .chain(
            Locale::ALL
                .iter()
                .map(|locale| format!("`{}`", locale.code())),
        )
        .collect();
    lines.push(row(&header.iter().map(String::as_str).collect::<Vec<_>>()));
    lines.push(row(&["---"; 3]));
    let cell = |locale: Locale, reads: Locale, cross_checks: &[Locale]| {
        if locale == reads {
            "reads"
        } else if cross_checks.contains(&locale) {
            "cross-checks"
        } else {
            "—"
        }
    };
    let mut locale_rows = vec![(SAMPLE.label, SAMPLE.reads, Vec::new())];
    locale_rows.extend(manifests.iter().map(|manifest| {
        (
            manifest.label.as_str(),
            manifest.reads,
            manifest.cross_checks.clone(),
        )
    }));
    for (label, reads, cross_checks) in &locale_rows {
        let mut cells = vec![*label];
        cells.extend(
            Locale::ALL
                .iter()
                .map(|locale| cell(*locale, *reads, cross_checks)),
        );
        lines.push(row(&cells));
    }

    lines
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use std::io;

    use super::{
        CAPTURED, Locale, Milestones, Mode, census_lines, class_runs, current_milestone, discover,
        entries, field, ids_count, listed, listing, manifest, mode, quoted, records, render, run,
        site_locale, stale, startup_figures, transcription_locale,
    };
    use crate::write::Scratch;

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

    /// A manifest for an engine named `name`, with every value a well-formed one.
    fn well_formed(name: &str, label: &str, reads: &str, cross_checks: &str) -> String {
        format!(
            "# A comment.\n\nname = \"{name}\"\nlabel = \"{label}\"\nlanguage = \"{label}\"\n\
             reads = \"{reads}\"\nreads_site = \"engines/{name}/build\"\n\
             cross_checks = {cross_checks}\ncross_check_site = \"engines/{name}/test\"\n\
             toolchain = \"{name}c\"\nbuild = \"{name}-build\"\ntest = \"{name}-test\"\n\
             gate = \"{name}-gate\"\ncensus = \"census-{name}\"\n\
             executable = \"target/{name}/engine\"\nverification_stage = \"ci\"\n"
        )
    }

    #[test]
    fn manifest_commands_cannot_select_options_or_leave_the_tree() {
        let source = well_formed("ocaml", "OCaml", "en", "[\"ja\"]");
        let tracked = ["engines/ocaml/build", "engines/ocaml/test"]
            .into_iter()
            .collect();
        let read = |text: &str| manifest("engines/ocaml/engine.toml", "ocaml", text, &tracked);
        read(&source).expect("the unmodified manifest is valid");
        for (field, value) in [
            ("ocaml-gate", "--summary"),
            ("ocaml-build", "-n"),
            ("ocamlc", "../compiler"),
            ("target/ocaml/engine", "/bin/another-engine"),
            ("target/ocaml/engine", "target/../elsewhere"),
        ] {
            let input = source.replace(field, value);
            assert_ne!(input, source);
            let errors = read(&input).expect_err("invalid command");
            assert!(errors.iter().any(|error| error.contains(value)));
        }
    }

    #[test]
    fn the_optional_engine_check_runs_only_the_manifest_gates() {
        let gate = crate::gate("available-engines");
        assert_eq!(gate.map(|g| g.name), Some("available-engines"));
        let run = gate.expect("engine discovery").run;
        let failure = run(&["another-gate".to_owned()]).expect_err("only registered gates");
        assert_eq!(failure.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn a_required_engine_milestone_cannot_select_an_empty_suite() {
        let gate = crate::gate("engine-milestone");
        assert_eq!(gate.map(|g| g.name), Some("engine-milestone"));
        let run = gate.expect("engine suite").run;
        let args = ["haskell", "0"].map(str::to_owned);
        let failure = run(&args).expect_err("no selected cases");
        assert_eq!(failure.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn a_manifest_is_one_quoted_value_to_a_line() {
        let source = well_formed("haskell", "Haskell", "ja", "[\"en\"]");
        let tracked: BTreeSet<&str> = ["engines/haskell/build", "engines/haskell/test"]
            .into_iter()
            .collect();
        let read = manifest("engines/haskell/engine.toml", "haskell", &source, &tracked)
            .expect("a well-formed manifest");
        assert_eq!(read.name, "haskell");
        assert_eq!(read.reads, Locale::Japanese);
        assert_eq!(read.cross_checks, [Locale::English]);
        assert_eq!(read.executable, "target/haskell/engine");
        assert_eq!(
            read.recipes(),
            [
                ("build", "haskell-build"),
                ("test", "haskell-test"),
                ("gate", "haskell-gate"),
                ("census", "census-haskell")
            ]
        );
        let none = well_formed("haskell", "Haskell", "ja", "[]");
        assert_eq!(
            manifest("engines/haskell/engine.toml", "haskell", &none, &tracked)
                .expect("an empty list is a list")
                .cross_checks,
            []
        );
    }

    /// Every way a manifest can fail to be one `sed` reads, each reported on its line.
    #[test]
    fn a_manifest_sed_would_misread_is_refused() {
        let source = "name = \"a\"\n  label = \"A\"\nlanguage=\"A\"\nreads = \"en\" # trailing\n\
                      cross_checks = \"ja\"\ntoolchain = \"a\\\\b\"\nbuild = \"\"\nbuild = \"b\"\n\
                      [table]\nextra = \"x\"\n";
        let problems = entries("e.toml", source).expect_err("nothing here is well formed");
        for expected in [
            "e.toml:2: `  label = \"A\"` is not `key = value`",
            "e.toml:3: `language=\"A\"` is not `key = value`",
            "e.toml:4: `reads` is not one quoted value",
            "e.toml:5: `cross_checks` is not a list of quoted values",
            "e.toml:6: `toolchain` is not one quoted value",
            "e.toml:7: `build` is not one quoted value",
            "e.toml:9: `[table]` is not `key = value`",
            "e.toml:10: `extra` is no key a manifest states",
            "e.toml: states no `label`",
            "e.toml: states no `verification_stage`",
        ] {
            assert!(
                problems.iter().any(|problem| problem.starts_with(expected)),
                "{expected}: {problems:#?}"
            );
        }
        let twice = entries("e.toml", "name = \"a\"\nname = \"b\"\n").expect_err("twice");
        assert!(
            twice[0].contains("e.toml:2: states `name` a second time"),
            "{twice:#?}"
        );
        assert_eq!(
            listed("[\"en\", \"ja\"]"),
            Some(vec!["en".to_owned(), "ja".to_owned()])
        );
        assert_eq!(listed("[\"en\",\"ja\"]"), None);
        assert_eq!(quoted("\"a\"b\""), None);
    }

    /// What a well-formed manifest can still state wrongly about its engine and the tree.
    #[test]
    fn a_manifest_is_held_to_its_directory_and_the_tree() {
        {
            let tracked: BTreeSet<&str> = std::iter::once("engines/haskell/build").collect();
            let source = well_formed("haskel", "Has kell", "fr", "[\"en\", \"en\", \"xx\"]")
                .replace("build = \"haskel-build\"", "build = \"haskel build\"");
            let problems = manifest("engines/haskell/engine.toml", "haskell", &source, &tracked)
                .expect_err("every value is wrong");
            for expected in [
                "names the engine `haskel`, and its directory is `engines/haskell/`",
                "labels the engine `Has kell`",
                "reads `fr`, which is neither",
                "cross-checks `en` twice",
                "cross-checks `xx`, which is neither",
                "`build` is `haskel build`",
                "`reads_site` names `engines/haskel/build`, which is not a file of the tree",
                "`cross_check_site` names `engines/haskel/test`",
            ] {
                assert!(
                    problems.iter().any(|problem| problem.contains(expected)),
                    "{expected}: {problems:#?}"
                );
            }
        }
        {
            let own = well_formed("haskell", "Haskell", "ja", "[\"ja\"]");
            let tracked: BTreeSet<&str> = ["engines/haskell/build", "engines/haskell/test"]
                .into_iter()
                .collect();
            let problems = manifest("engines/haskell/engine.toml", "haskell", &own, &tracked)
                .expect_err("a cross-check of its own transcription");
            assert!(
                problems[0].contains("cross-checks `ja`, the transcription it reads"),
                "{problems:#?}"
            );
        }
    }

    /// Every directory under `engines/` is an engine with a manifest, and no two share a label.
    #[test]
    fn every_engine_directory_holds_its_manifest() {
        {
            let ocaml = well_formed("ocaml", "OCaml", "ja", "[\"en\"]");
            let racket = well_formed("racket", "Ocaml", "en", "[\"ja\"]");
            let (tracked, mut read) = fixture_checkout(&[
                ("engines/census-all.sh", ""),
                ("engines/ocaml/engine.toml", &ocaml),
                ("engines/ocaml/build", ""),
                ("engines/ocaml/test", ""),
                ("engines/racket/engine.toml", &racket),
                ("engines/racket/build", ""),
                ("engines/racket/test", ""),
                ("engines/haskell/README.md", ""),
            ]);
            let (found, problems) = discover(&tracked, &mut read).expect("the fixture reads");
            assert_eq!(
                found
                    .iter()
                    .map(|each| each.name.as_str())
                    .collect::<Vec<_>>(),
                ["ocaml", "racket"],
                "in directory order, and a directory with no manifest is not an engine"
            );
            assert_eq!(problems.len(), 2, "{problems:#?}");
            assert!(
                problems[0].starts_with("engines/haskell/ holds no engine.toml"),
                "{problems:#?}"
            );
            assert!(
                problems[1].contains("as engines/ocaml/engine.toml labels its own"),
                "{problems:#?}"
            );
        }

        {
            let (tracked, mut read) = fixture_checkout(&[("engines/census-all.sh", "")]);
            let (found, problems) = discover(&tracked, &mut read).expect("the fixture reads");
            assert_eq!(found, []);
            assert!(
                problems[0].starts_with("engines/ holds no engine"),
                "{problems:#?}"
            );
        }
    }

    #[test]
    fn milestone_prefixes_count_the_last_case_above_u64() {
        let partition = Milestones {
            counts: vec![u64::MAX, 1],
            current: 2,
        };
        assert_eq!(partition.through(2).to_string(), "18446744073709551616");
    }

    #[test]
    fn current_names_exactly_one_milestone() {
        assert_eq!(current_milestone("1\n# note\n2\n"), None);
        assert_eq!(current_milestone("1\n1\n"), None);
        assert_eq!(current_milestone("1\n# note\n"), Some(1));
        assert_eq!(current_milestone("1\ninvalid\n"), None);
    }

    #[test]
    fn a_shared_milestone_list_is_read_once() {
        let ocaml = well_formed("ocaml", "OCaml", "ja", "[\"en\"]");
        let racket = well_formed("racket", "Racket", "en", "[\"ja\"]");
        let (tracked, mut read) = fixture_checkout(&[
            ("engines/ocaml/engine.toml", &ocaml),
            ("engines/ocaml/build", ""),
            ("engines/ocaml/test", ""),
            ("engines/ocaml/milestones/CURRENT", "1\n"),
            ("engines/racket/engine.toml", &racket),
            ("engines/racket/build", ""),
            ("engines/racket/test", ""),
            ("engines/racket/milestones/CURRENT", "2\n"),
            ("crates/jlreq-conformance/milestones/M1.ids", "a\nb\n"),
            ("crates/jlreq-conformance/milestones/M2.ids", "c\n"),
        ]);
        let mut calls = Vec::new();
        let (_, selections, errors) = super::read_engines(&tracked, |path| {
            if path.starts_with("crates/jlreq-conformance/milestones/") {
                calls.push(path.to_owned());
            }
            read(path)
        })
        .expect("the fixture is readable");
        assert_eq!(errors, Vec::<String>::new());
        assert_eq!(selections.len(), 2);
        assert_eq!(calls.len(), 2);
        assert_eq!(
            selections
                .get("ocaml")
                .map(|selected| selected.through(selected.current)),
            Some(2)
        );
        assert_eq!(
            selections
                .get("racket")
                .map(|selected| selected.through(selected.current)),
            Some(3)
        );
    }

    fn milestones(
        tracked: &[String],
        engine: &str,
        mut read: impl FnMut(&str) -> io::Result<String>,
    ) -> io::Result<Result<Milestones, super::EngineError>> {
        match super::milestone_lists(tracked, &mut read)? {
            Ok(lists) => lists.select(engine, read),
            Err(problem) => Ok(Err(problem)),
        }
    }

    #[test]
    fn only_shared_milestone_paths_can_list_cases() {
        let first = "crates/jlreq-conformance/milestones/M1.ids";
        for other in [
            "engines/ocaml/milestones/M1.ids",
            "crates/jlreq-conformance/milestones/M01.ids",
            "crates/jlreq-conformance/milestones/M+1.ids",
            "crates/jlreq-conformance/milestones/extra/M1.ids",
            "crates/jlreq-conformance/milestones/M1.IDS",
            "crates/jlreq-conformance/milestones/M0.ids",
        ] {
            let (files, read) = fixture_checkout(&[(first, "a\n"), (other, "b\n")]);
            assert!(
                super::milestone_lists(&files, read)
                    .expect("the fixture is readable")
                    .is_err_and(|error| error.contains(other))
            );
        }
    }

    /// A shared partition and the milestone selection for one engine.
    #[test]
    fn a_milestone_partition_is_read_from_its_files() {
        let read_ocaml = |files: &[(&str, &str)]| {
            let (tracked, read) = fixture_checkout(files);
            milestones(&tracked, "ocaml", read)
        };

        let header = "# SPDX\n\ncase/a\ncase/b # note\n";
        let partition = read_ocaml(&[
            ("Cargo.toml", ""),
            ("crates/jlreq-conformance/milestones/M1.ids", header),
            ("crates/jlreq-conformance/milestones/M2.ids", "case/c\n"),
            (
                "crates/jlreq-conformance/milestones/M2.txt",
                "case/d\ncase/e\n",
            ),
            ("engines/ocaml/milestones/CURRENT", "# the milestone\n2\n"),
            ("engines/ocaml/milestones/README.md", "M3\n"),
            ("engines/racket/milestones/CURRENT", "1\n"),
        ])
        .expect("every file the partition names is in the fixture");
        assert_eq!(
            partition,
            Ok(Milestones {
                counts: vec![2, 1],
                current: 2,
            }),
            "the shared lists and the OCaml selection determine the partition"
        );

        let unreadable = milestones(
            &["crates/jlreq-conformance/milestones/M1.ids".to_owned()],
            "ocaml",
            |_| Err(io::Error::other("unreadable")),
        )
        .expect_err("the milestone listing is unreadable");
        assert_eq!(unreadable.to_string(), "unreadable");

        let none = read_ocaml(&[
            ("engines/ocaml/milestones/CURRENT", "1\n"),
            ("crates/jlreq-conformance/milestones/M1.txt", "case/a\n"),
        ])
        .expect("nothing is read");
        assert!(
            none.as_ref()
                .is_err_and(|problem| problem.contains("holds no M<n>.ids file")),
            "{none:?}"
        );

        let gap = read_ocaml(&[
            ("crates/jlreq-conformance/milestones/M1.ids", "case/a\n"),
            ("crates/jlreq-conformance/milestones/M3.ids", "case/b\n"),
            ("engines/ocaml/milestones/CURRENT", "3\n"),
        ])
        .expect("every file the partition names is in the fixture");
        assert!(
            gap.as_ref()
                .is_err_and(|problem| problem.contains("skip M2")),
            "{gap:?}"
        );

        let unclaimed = read_ocaml(&[
            ("crates/jlreq-conformance/milestones/M1.ids", "case/a\n"),
            ("engines/ocaml/milestones/CURRENT", "# none yet\n"),
        ])
        .expect("every file the partition names is in the fixture");
        assert!(
            unclaimed
                .as_ref()
                .is_err_and(|problem| problem.contains("CURRENT names no milestone")),
            "{unclaimed:?}"
        );

        assert!(
            read_ocaml(&[("crates/jlreq-conformance/milestones/M1.ids", "case/a\n")]).is_err(),
            "a partition with no CURRENT cannot say what the gate runs"
        );
        assert_eq!(ids_count("# header\n\ncase/one\ncase/two # note\n"), 2);
        assert_eq!(current_milestone("# comment\n\n9\n"), Some(9));
        assert_eq!(current_milestone("# nothing\n"), None);
        let incomplete = Milestones {
            counts: vec![2, 3],
            current: 1,
        };
        assert_eq!(incomplete.through(0), 0);
        assert_eq!(incomplete.through(2), 5);
        assert!(!incomplete.complete());
    }

    /// The sample engine first, then every engine that claims the whole suite, and nothing when none does.
    #[test]
    fn the_census_compares_the_sample_engine_with_every_complete_engine() {
        let tracked: BTreeSet<&str> = [
            "engines/a/build",
            "engines/a/test",
            "engines/b/build",
            "engines/b/test",
        ]
        .into_iter()
        .collect();
        let engine = |name: &str, label: &str| {
            manifest(
                &format!("engines/{name}/engine.toml"),
                name,
                &well_formed(name, label, "ja", "[]"),
                &tracked,
            )
            .expect("well formed")
        };
        let manifests = [engine("a", "Alpha"), engine("b", "Beta")];
        let partition = |current: usize| Milestones {
            counts: vec![1, 1],
            current,
        };
        let milestones: BTreeMap<String, Milestones> = [
            ("a".to_owned(), partition(2)),
            ("b".to_owned(), partition(1)),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            census_lines(&manifests, &milestones),
            Ok(vec![
                "_sample-engine Rust=target/debug/jlreq-sample-engine".to_owned(),
                "a-test Alpha=target/a/engine".to_owned(),
            ])
        );
        let unstarted: BTreeMap<String, Milestones> =
            std::iter::once(("a".to_owned(), partition(0))).collect();
        assert!(
            census_lines(&manifests, &unstarted)
                .is_err_and(|problem| problem.contains("no engine's milestones/CURRENT"))
        );
    }

    /// Each engine's build rule, and the ways one can fail to name a single locale.
    #[test]
    fn a_transcription_locale_is_read_from_the_build() {
        let rule = |locales: [&str; 6]| {
            let tables = (1..=6)
                .zip(locales)
                .map(|(table, locale)| {
                    format!("  %{{project_root}}/spec/captured/table{table}.{locale}.tsv\n")
                })
                .collect::<Vec<_>>()
                .concat();
            format!("; a comment naming spec/captured/table1.en.tsv\n{tables}")
        };
        assert_eq!(site_locale("dune", &rule(["ja"; 6])), Ok(Locale::Japanese));
        assert!(
            site_locale("dune", &rule(["ja", "ja", "en", "ja", "ja", "ja"]))
                .is_err_and(|problem| problem.contains("more than one"))
        );
        assert!(
            site_locale(
                "dune",
                "(embed-file \"../../spec/captured/table1.ja.tsv\")\n"
            )
            .is_err_and(|problem| problem.contains("all six"))
        );
        assert!(
            site_locale("dune", "spec/captured/table1.fr.tsv\n")
                .is_err_and(|problem| problem.contains("no locale"))
        );
        let generated: Vec<(String, String)> = (1..=6)
            .map(|table| {
                (
                    "t.rs".to_owned(),
                    format!("//! Source: `{CAPTURED}{table}.en.tsv`\n"),
                )
            })
            .collect();
        assert_eq!(
            transcription_locale(&generated, CAPTURED),
            Ok(Locale::English)
        );
        assert_eq!(Locale::read("japanese"), Some(Locale::Japanese));
        assert_eq!(Locale::from_code("japanese"), None);
    }

    /// The small readers the startup figures and the generated file are written with.
    #[test]
    fn the_figures_are_written_the_way_a_sentence_lists_them() {
        assert_eq!(listing(&[]), "");
        assert_eq!(listing(&["a".to_owned()]), "a");
        assert_eq!(listing(&["a".to_owned(), "b".to_owned()]), "a and b");
        assert_eq!(
            listing(&["a".to_owned(), "b".to_owned(), "c".to_owned()]),
            "a, b and c"
        );
        let classes: BTreeSet<&str> = ["cl-01", "cl-02", "cl-03", "cl-05", "cl-07", "cl-08"]
            .into_iter()
            .collect();
        assert_eq!(
            class_runs(&classes),
            "cl-01 to cl-03, cl-05 and cl-07 to cl-08"
        );
        assert_eq!(
            records("# comment\nheader\ta\n\none\t1\ntwo\n"),
            vec![vec!["one", "1"], vec!["two"]]
        );
        assert_eq!(field(&["one"], 1), "");
    }

    /// A fixture `spec/`, small enough to count by eye.
    #[test]
    fn the_startup_figures_are_derived_from_spec() {
        let table = |edge: bool, extra: &str| {
            let axis: Vec<&str> = if edge {
                vec!["cl-01", "cl-02", "line-head"]
            } else {
                vec!["cl-01", "cl-02"]
            };
            let mut source = "# [capture]\nsource\ttable\tbefore\tafter\ttoken\tnote\n".to_owned();
            for before in &axis {
                for after in &axis {
                    let after = if *after == "line-head" {
                        "line-end"
                    } else {
                        after
                    };
                    source.push_str("x.pdf\t1\t");
                    source.push_str(before);
                    source.push('\t');
                    source.push_str(after);
                    source.push_str("\t\t\n");
                }
            }
            source.push_str(extra);
            source
        };
        let mut files: Vec<(String, String)> = vec![
            (
                "spec/derived/appendix-a.tsv".to_owned(),
                "# generated\nclass\tkey\tremark-en\tremark-ja\ncl-01\t2018\ta\tb\ncl-01\t2018\t\t\ncl-02\t2019\n".to_owned(),
            ),
            ("spec/derived/folding.tsv".to_owned(), "source\ttarget\n3000\t0020\n".to_owned()),
            ("spec/derived/ideographs.tsv".to_owned(), "first\tlast\n".to_owned()),
            ("spec/derived/scripts.tsv".to_owned(), "script\tfirst\tlast\nH\t1\t2\nK\t3\t4\n".to_owned()),
            ("spec/derived/classes.tsv".to_owned(), "class\tname\ncl-01\ta\ncl-02\tb\ncl-03\tc\n".to_owned()),
            ("spec/derived/questions.tsv".to_owned(), "question\na\nb\n".to_owned()),
        ];
        for number in 1..=6 {
            for locale in ["en", "ja"] {
                let edge = number != 2 && number != 6;
                let extra = if number == 4 && locale == "ja" {
                    "x.pdf\t4\tcl-02\tcl-02\t\t\n"
                } else {
                    ""
                };
                files.push((
                    format!("spec/captured/table{number}.{locale}.tsv"),
                    table(edge, extra),
                ));
            }
        }
        let borrowed: Vec<(&str, &str)> = files
            .iter()
            .map(|(path, source)| (path.as_str(), source.as_str()))
            .collect();
        let (_, read) = fixture_checkout(&borrowed);
        let figures = startup_figures(read).expect("every file is in the fixture");
        let written: Vec<String> = figures
            .iter()
            .map(|(source, figure)| format!("{source}: {figure}"))
            .collect();
        assert_eq!(
            written,
            [
                "`spec/derived/appendix-a.tsv`: 3 rows; 2 distinct (class, key) listings; 2 distinct keys; 2 distinct (en, ja) Remarks pairs",
                "`spec/derived/appendix-a.tsv`, listed more than once: `cl-01 2018`",
                "`spec/derived/folding.tsv`: 1 rows",
                "`spec/derived/ideographs.tsv`: 0 ranges",
                "`spec/derived/scripts.tsv`: 2 ranges",
                "`spec/derived/classes.tsv`: 3 classes; cl-03 on no matrix axis",
                "`spec/derived/questions.tsv`: 2 questions",
                "Tables 1, 3, 4 in en, 5 (`spec/captured/`): 9 cells each, 3 by 3, the line edge on the axes",
                "Tables 2, 6 (`spec/captured/`): 4 cells each, 2 by 2, no line edge",
                "Table 4 in ja (`spec/captured/`): 10 cells, 3 by 3, the line edge on the axes",
                "The matrix axes: the line edge and 2 classes, cl-01 to cl-02",
            ],
            "{written:#?}"
        );
    }

    /// A fixture engine, rendered: every section, and a milestone the gate does not hold yet.
    #[test]
    fn the_generated_file_states_every_engine() {
        let tracked: BTreeSet<&str> = ["engines/haskell/build", "engines/haskell/test"]
            .into_iter()
            .collect();
        let haskell = manifest(
            "engines/haskell/engine.toml",
            "haskell",
            &well_formed("haskell", "Haskell", "ja", "[\"en\"]"),
            &tracked,
        )
        .expect("well formed");
        let milestones: BTreeMap<String, Milestones> = std::iter::once((
            "haskell".to_owned(),
            Milestones {
                counts: vec![3, 2],
                current: 1,
            },
        ))
        .collect();
        let figures = vec![(
            "`spec/derived/questions.tsv`".to_owned(),
            "23 questions".to_owned(),
        )];
        let rendered = render(&[haskell], &milestones, &figures);
        assert!(rendered.contains("](../../crates/jlreq-conformance/milestones/)"));
        assert!(!rendered.contains("each engine's milestone files"));
        for expected in [
            "<!-- SPDX-FileCopyrightText: 2026 jlreq contributors -->\n<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->\n",
            "| Haskell | Haskell | [`engines/haskell/`](../../engines/haskell/) | `just haskell-gate` | `ci` | `just census-haskell <kind>` |\n",
            "| Rust | reads | — |\n| Haskell | cross-checks | reads |\n",
            "`engines/haskell/milestones/CURRENT` is 1, so `just haskell-gate` runs M1 through M1.",
            "| M | Cases | Cumulative | Gate |\n| --- | ---: | ---: | --- |\n",
            "| M1 | 3 | 3 | held |\n| M2 | 2 | 5 | not yet |\n",
            "| `spec/derived/questions.tsv` | 23 questions |\n",
        ] {
            assert!(rendered.contains(expected), "{expected}\n{rendered}");
        }
        assert!(rendered.ends_with("|\n"));
    }

    #[test]
    fn a_stale_file_is_reported_at_its_first_differing_line() {
        assert_eq!(stale("a\nb\n", "a\nb\n"), Vec::<String>::new());
        let found = stale("a\nb\nc\n", "a\nx\nc\n");
        assert!(
            found[0].starts_with("docs/generated/engines.md:2: is not what"),
            "{found:#?}"
        );
        let shorter = stale("a\n", "a\nb\n");
        assert!(
            shorter[0].starts_with("docs/generated/engines.md:2:"),
            "{shorter:#?}"
        );
    }

    #[test]
    fn the_gate_takes_check_or_census_args_and_a_file() {
        assert_eq!(mode(&[]).expect("bare"), Mode::Write);
        assert_eq!(mode(&["--check".to_owned()]).expect("check"), Mode::Check);
        assert_eq!(
            mode(&["--census-args".to_owned(), "f".to_owned()]).expect("census"),
            Mode::CensusArguments("f".to_owned())
        );
        for wrong in [
            vec!["--bless".to_owned()],
            vec!["--census-args".to_owned()],
            vec!["--check".to_owned(), "x".to_owned()],
        ] {
            assert!(mode(&wrong).is_err(), "{wrong:?}");
            assert!(run(&wrong).is_err(), "{wrong:?}");
        }
    }

    /// The tree, held whole: the committed file is the one the manifests state.
    #[test]
    fn the_generated_file_is_the_one_the_tree_states() {
        let violations = run(&["--check".to_owned()]).expect("the engines gate runs");
        assert_eq!(violations, Vec::<String>::new());
    }

    /// The census arguments of this tree, written where they are asked for.
    #[test]
    fn the_census_arguments_of_this_tree_start_with_the_sample_engine() {
        let scratch = Scratch::new("census-args", &[]).expect("a scratch directory");
        let file = scratch.path().join("engines.txt");
        let violations = run(&["--census-args".to_owned(), file.display().to_string()])
            .expect("the engines gate runs");
        assert_eq!(violations, Vec::<String>::new());
        let written = fs::read_to_string(&file).expect("the file was written");
        let mut lines = written.lines();
        assert_eq!(
            lines.next(),
            Some("_sample-engine Rust=target/debug/jlreq-sample-engine")
        );
        let references = lines.collect::<Vec<_>>();
        for engine in [
            "haskell-test Haskell=target/haskell/jlreq-engine-haskell",
            "ocaml-test OCaml=target/dune/default/engines/ocaml/bin/jlreq_ocaml_engine.exe",
            "test-engine-racket Racket=engines/racket/bin/jlreq-engine-racket",
        ] {
            assert!(references.contains(&engine), "{written} omits {engine}");
        }
    }

    #[test]
    fn match_native_build_sites_to_repository_paths() {
        let manifest = well_formed("ocaml", "OCaml", "ja", "[\"en\"]");
        let (mut tracked, mut read) = fixture_checkout(&[
            ("engines/ocaml/engine.toml", &manifest),
            (r"engines/ocaml\build", ""),
            (r"engines\ocaml\test", ""),
        ]);
        let (found, problems) = discover(&tracked, &mut read).expect("engine files");
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(found.len(), 1);

        tracked.retain(|path| !path.ends_with("test"));
        let (incomplete, missing) = discover(&tracked, &mut read).expect("missing test site");
        assert_eq!(incomplete, Vec::new());
        assert!(matches!(missing.as_slice(), [reason] if reason.contains("engines/ocaml/test")));
    }
}
