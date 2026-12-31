// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Repository-wide checks that do not belong to a Cargo package.

mod decisions;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::engines::{self, Locale, Manifest};
use crate::facts::{CENSUS_SUMMARY, PROTOCOL_SUITE};
use crate::process;
use crate::shared::{self, Gate};
use crate::workflow::{Job, Workflow};

const MIN_CENSUS_FIGURE: u64 = 100;
const MIN_REQUEST_FIGURE: u64 = 1_000;

/// The repository-hygiene gate exposed by the dispatcher.
pub(crate) const GATE: Gate = Gate {
    name: "repository",
    purpose: concat!(
        "the workspace is release-ready, tracked UTF-8 files use LF, local Markdown ",
        "links resolve, every shell script is named by shellcheck, Cargo example outputs are unique, every documented census figure is the figure the census produced, ",
        "every CI check reaches the required status bridge through `ci-required`, the shared milestones ",
        "partition the published suite, and each engine.toml names recipes the Justfile has, a ",
        "verification stage that requires its gate, and the transcriptions its ",
        "build embeds, with the Rust sample engine reading en and some engine reading ja"
    ),
    reference: "CONTRIBUTING.md",
    run,
};

fn write_trace_support(root: &Path, arguments: &[String]) -> io::Result<Vec<String>> {
    if arguments != ["--write-trace-support"] {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected only --write-trace-support",
        ));
    }
    let [source, copy] = TRACE_SUPPORT.map(|name| root.join(name));
    let contents = fs::read_to_string(&source)?;
    if fs::symlink_metadata(&copy).is_ok_and(|entry| entry.is_file())
        && fs::read(&copy)? == contents.as_bytes()
    {
        return Ok(Vec::new());
    }
    crate::write::replace(&copy, &[&source], |pending| {
        crate::write::file(pending, contents.as_bytes())
    })?;
    Ok(Vec::new())
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let root = shared::workspace_root()?;
    if !arguments.is_empty() && arguments != ["--write-trace-support"] {
        return decisions::run(&root, &tracked_files(&root)?, arguments);
    }
    if !arguments.is_empty() {
        return write_trace_support(&root, arguments);
    }
    let files = tracked_files(&root)?;
    let tracked: Vec<String> = files
        .iter()
        .map(|file| shared::repository_path(file, &root))
        .collect::<io::Result<_>>()?;
    let read = |path: &str| fs::read_to_string(root.join(path));
    let justfile = read("Justfile")?;
    let (manifests, unread) = engines::discover(&tracked, read)?;
    let mut utf8_files = 0_usize;
    let mut documents = 0_usize;
    let mut links = 0_usize;
    let mut violations = release_ready_state_violations(&root)?;
    violations.extend(fuzz_target_violations(&root)?);
    violations.extend(error_code_violations(&root)?);
    violations.extend(census_figure_violations(&root, &files)?);
    violations.extend(ci_required_violations(&root)?);
    violations.extend(fuzz_harness_violations(&root)?);
    violations.extend(duplicated_source_violations(&root)?);
    violations.extend(ocaml_interface_violations(&root)?);
    violations.extend(racket_strictness_violations(&root)?);
    violations.extend(shellcheck_violations(&tracked, &justfile));
    violations.extend(example_target_violations(&tracked, read)?);
    violations.extend(unused_recipe_violations(&tracked, read)?);
    violations.extend(unread);
    violations.extend(milestone_partition_violations(&tracked, &manifests, read)?);
    violations.extend(manifest_violations(&manifests, &justfile, read)?);
    for file in &files {
        let bytes = fs::read(file)?;
        let Ok(source) = std::str::from_utf8(&bytes) else {
            continue;
        };
        utf8_files = utf8_files
            .checked_add(1)
            .ok_or_else(|| io::Error::other("repository count exceeds the host range"))?;
        let relative_path = shared::repository_path(file, &root)?;
        if source.contains('\r') {
            violations.push(format!(
                "{relative_path}: contains CR; tracked UTF-8 files use LF"
            ));
        }
        if file.extension().is_none_or(|extension| extension != "md") {
            continue;
        }
        documents = documents
            .checked_add(1)
            .ok_or_else(|| io::Error::other("repository count exceeds the host range"))?;
        for link in local_links(source) {
            links = links
                .checked_add(1)
                .ok_or_else(|| io::Error::other("repository count exceeds the host range"))?;
            if let Some(message) = unresolved_link(&root, file, &link.target)? {
                violations.push(format!("{relative_path}:{}: {message}", link.line));
            }
        }
    }
    println!(
        "repository: examined {utf8_files} tracked UTF-8 file(s) and {links} local link(s) \
         in {documents} Markdown file(s)",
    );
    Ok(violations)
}

fn shellcheck_violations(tracked: &[String], justfile: &str) -> Vec<String> {
    let mut scripts = tracked
        .iter()
        .map(String::as_str)
        .filter(|path| {
            Path::new(path)
                .extension()
                .and_then(std::ffi::OsStr::to_str)
                .is_some_and(|extension| extension.eq_ignore_ascii_case("sh"))
        })
        .collect::<Vec<_>>();
    scripts.sort_unstable();
    let expected = format!("    shellcheck {}", scripts.join(" "));
    let actual = justfile
        .lines()
        .skip_while(|line| *line != "shellcheck:")
        .nth(1);
    if actual == Some(expected.as_str()) {
        Vec::new()
    } else {
        vec![format!(
            "Justfile: shellcheck must name every repository shell script exactly once in path order: {expected}"
        )]
    }
}

fn example_target_violations<F>(files: &[String], mut read: F) -> io::Result<Vec<String>>
where
    F: FnMut(&str) -> io::Result<String>,
{
    let packages: BTreeSet<String> = files
        .iter()
        .filter_map(|file| file.strip_suffix("/Cargo.toml"))
        .map(str::to_owned)
        .collect();
    let mut owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for file in files {
        let Some((package, relative)) = file.split_once("/examples/") else {
            continue;
        };
        if !packages.contains(package) {
            continue;
        }
        if let Some(name) = automatic_example_name(relative) {
            owners
                .entry(name.to_owned())
                .or_default()
                .insert(package.to_owned());
        }
    }
    for package in packages {
        let manifest = format!("{package}/Cargo.toml");
        for name in declared_example_names(&read(&manifest)?) {
            owners.entry(name).or_default().insert(package.clone());
        }
    }
    Ok(owners
        .into_iter()
        .filter(|(_, package_names)| package_names.len() > 1)
        .map(|(name, package_names)| {
            format!(
                "Cargo example target `{name}` is emitted by {}; example target names must be workspace-unique",
                package_names.into_iter().collect::<Vec<_>>().join(", ")
            )
        })
        .collect())
}

fn automatic_example_name(relative: &str) -> Option<&str> {
    if let Some(name) = relative
        .strip_suffix(".rs")
        .filter(|name| !name.contains('/'))
    {
        return Some(name);
    }
    relative
        .strip_suffix("/main.rs")
        .filter(|name| !name.contains('/'))
}

fn declared_example_names(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut example = false;
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.starts_with('[') {
            example = line == "[[example]]";
            continue;
        }
        if !example {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "name" {
            continue;
        }
        let Some(name) = value
            .trim()
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
        else {
            continue;
        };
        names.push(name.to_owned());
    }
    names
}

/// Each package needs a local reader for its archived tests.
const TRACE_SUPPORT: [&str; 2] = [
    "crates/jlreq-core/tests/trace_support/mod.rs",
    "crates/jlreq/tests/trace_support/mod.rs",
];

const DUPLICATED: [[&str; 2]; 2] = [
    TRACE_SUPPORT,
    [
        "crates/jlreq-conformance/tests/lock_support/mod.rs",
        "crates/jlreq/tests/behavior_support/lock.rs",
    ],
];

/// Hold every deliberately duplicated file to its twin.
fn duplicated_source_violations(root: &Path) -> io::Result<Vec<String>> {
    let mut violations = Vec::new();
    for [one, other] in DUPLICATED {
        let first = fs::read_to_string(root.join(one))?;
        let second = fs::read_to_string(root.join(other))?;
        if first != second {
            let repair = if [one, other] == TRACE_SUPPORT {
                "run `just generate` to copy the trace reader from jlreq-core"
            } else {
                "keep the lock readers identical"
            };
            violations.push(format!("{other} differs from {one}, {repair}"));
        }
    }
    Ok(violations)
}

fn ocaml_interface_violations(root: &Path) -> io::Result<Vec<String>> {
    let mut files = Vec::new();
    files_beneath(&root.join("engines/ocaml"), &mut files)?;
    let mut violations = Vec::new();
    for file in &files {
        if file.extension().is_some_and(|extension| extension == "ml") {
            let interface = file.with_extension("mli");
            if !path_is_file(&interface)? {
                let relative = shared::repository_path(file, root)?;
                violations.push(format!(
                    "{relative}: has no `{}` interface",
                    interface
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or(".mli")
                ));
            }
        }
        if file.file_name().is_none_or(|name| name != "dune") {
            continue;
        }
        let source = fs::read_to_string(file)?;
        let targets = dune_targets(&source);
        for implementation in targets.iter().filter(|target| {
            Path::new(target)
                .extension()
                .is_some_and(|extension| extension == "ml")
        }) {
            let interface = format!("{implementation}i");
            if !targets.contains(&interface) {
                let relative = shared::repository_path(file, root)?;
                violations.push(format!(
                    "{relative}: generates `{implementation}` without `{interface}`"
                ));
            }
        }
    }
    Ok(violations)
}

fn files_beneath(directory: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            files_beneath(&path, files)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}

fn dune_targets(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| line.split(';').next())
        .filter_map(|line| line.trim().strip_prefix("(targets "))
        .filter_map(|line| line.strip_suffix(')'))
        .flat_map(str::split_whitespace)
        .map(str::to_owned)
        .collect()
}

fn racket_strictness_violations(root: &Path) -> io::Result<Vec<String>> {
    let mut files = Vec::new();
    files_beneath(&root.join("engines/racket"), &mut files)?;
    let mut violations = Vec::new();
    for file in files
        .iter()
        .filter(|file| file.extension().is_some_and(|extension| extension == "rkt"))
    {
        let relative = shared::repository_path(file, root)?;
        let source = fs::read_to_string(file)?;
        if file.file_name().is_some_and(|name| name != "info.rkt")
            && source.lines().next() != Some("#lang typed/racket/base")
        {
            violations.push(format!(
                "{relative}:1: must start with `#lang typed/racket/base`"
            ));
        }
        let tokens = match crate::comments::racket_tokens(&source) {
            Ok(tokens) => tokens,
            Err(error) => {
                violations.push(format!("{relative}:{error}"));
                continue;
            },
        };
        for (line, token) in &tokens {
            let reason = match *token {
                "require/typed" => "must not weaken a module boundary with `require/typed`",
                "cast" => "must not replace proof with `cast`",
                "list-ref" => "must express list position through structure, not `list-ref`",
                "set!" => "must return state explicitly, not use `set!`",
                _ => continue,
            };
            violations.push(format!("{relative}:{line}: {reason}"));
        }
        if let Some(line) = external_json_import(&tokens) {
            violations.push(format!(
                "{relative}:{line}: must use the typed local JSON implementation, not `json`"
            ));
        }
    }
    Ok(violations)
}

fn external_json_import(tokens: &[(usize, &str)]) -> Option<usize> {
    for (start, pair) in tokens.windows(2).enumerate() {
        let [(.., open), (.., command)] = pair else {
            continue;
        };
        if !matches!(*open, "(" | "[" | "{") || *command != "require" {
            continue;
        }
        let mut nesting = Vec::new();
        for (line, token) in tokens.iter().skip(start) {
            if matches!(*token, "(" | "[" | "{") {
                nesting.push(());
            } else if matches!(*token, ")" | "]" | "}") {
                if nesting.pop().is_none() || nesting.is_empty() {
                    break;
                }
            } else if *token == "json" {
                return Some(*line);
            }
        }
    }
    None
}

/// The manual workflow that gives each fuzz harness a longer run.
const EXTENDED_FUZZ: &str = ".github/workflows/fuzz-scheduled.yml";

/// Require every fuzz harness to be one harness everywhere it is named.
///
/// Six places name a target: its file under `fuzz/fuzz_targets/`, the `[[bin]]` entry that builds it, its seed directory, the `fuzz-check` recipe, the matrix of [`EXTENDED_FUZZ`], and the sentence in `CONTRIBUTING.md` that counts the harnesses.
/// A harness that neither campaign names never runs.
fn fuzz_harness_violations(root: &Path) -> io::Result<Vec<String>> {
    let directory = root.join("fuzz").join("fuzz_targets");
    let mut targets = BTreeSet::new();
    for entry in fs::read_dir(&directory)? {
        let path = entry?.path();
        if path.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        if let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) {
            targets.insert(name.to_owned());
        }
    }
    let mut violations = Vec::new();
    if targets.is_empty() {
        return Ok(vec![
            "fuzz/fuzz_targets/ holds no harness; this check cannot state that they agree"
                .to_owned(),
        ]);
    }
    let manifest = fs::read_to_string(root.join("fuzz").join("Cargo.toml"))?;
    let justfile = fs::read_to_string(root.join("Justfile"))?;
    let workflow = fs::read_to_string(root.join(EXTENDED_FUZZ))?;
    for target in &targets {
        if !manifest.contains(&format!("name = \"{target}\"")) {
            violations.push(format!(
                "fuzz/Cargo.toml: no `[[bin]]` builds the harness `{target}`"
            ));
        }
        if !path_is_directory(&root.join("fuzz/seeds").join(target))? {
            violations.push(format!("fuzz/seeds/{target}/ does not exist"));
        }
        violations.extend(campaigns_without(target, &justfile, &workflow));
    }
    let stated = fs::read_to_string(root.join("CONTRIBUTING.md"))?;
    let counted = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ]
    .get(targets.len())
    .copied()
    .unwrap_or_default();
    if !stated.contains(&format!("the {counted} separate nightly harnesses")) {
        violations.push(format!(
            "CONTRIBUTING.md: fuzz/fuzz_targets/ holds {count} harness(es); the text does not say \
             `the {counted} separate nightly harnesses`",
            count = targets.len()
        ));
    }
    Ok(violations)
}

/// Name each fuzz campaign that doesn't run `target`: the recipe of a `Justfile` and the matrix of the extended workflow.
fn campaigns_without(target: &str, justfile: &str, workflow: &str) -> Vec<String> {
    let has = |source: &str, expected: &str| source.lines().any(|line| line.trim() == expected);
    let mut violations = Vec::new();
    if !has(justfile, &format!("just _fuzz-target {target} 30")) {
        violations.push(format!(
            "Justfile: `fuzz-check` does not run `{target}` for 30 seconds"
        ));
    }
    if !has(workflow, &format!("- {target}")) {
        violations.push(format!(
            "{EXTENDED_FUZZ}: the matrix does not name `{target}`"
        ));
    }
    violations
}

/// Pin the Linux target because a musl build of `cargo-fuzz` can select its own target.
/// `AddressSanitizer` can't fuzz a statically linked musl target.
fn fuzz_target_violations(root: &Path) -> io::Result<Vec<String>> {
    let source = fs::read_to_string(root.join("Justfile"))?;

    let Some((_, header)) = source.split_once("_fuzz-target target seconds:") else {
        return Ok(vec![
            "Justfile: missing the generic _fuzz-target recipe".to_owned(),
        ]);
    };
    let Some((_, rest)) = header.split_once('\n') else {
        return Ok(vec![
            "Justfile: the generic _fuzz-target recipe has no body".to_owned(),
        ]);
    };
    let recipe = rest.split("\n[private]\n").next().unwrap_or(rest);
    if recipe.contains(r#"if os() == "linux" { "--target x86_64-unknown-linux-gnu" } else { "" }"#)
    {
        Ok(Vec::new())
    } else {
        Ok(vec![
            "Justfile: generic Linux fuzzing must explicitly target x86_64-unknown-linux-gnu"
                .to_owned(),
        ])
    }
}

fn milestone_partition_violations(
    tracked: &[String],
    manifests: &[Manifest],
    mut read: impl FnMut(&str) -> io::Result<String>,
) -> io::Result<Vec<String>> {
    let suite = read(PROTOCOL_SUITE)?;
    let published: BTreeSet<String> = suite
        .lines()
        .filter_map(|line| line.split_once(r#""id":""#))
        .filter_map(|(_, rest)| rest.split_once('"'))
        .map(|(id, _)| id.to_owned())
        .collect();
    let mut violations = Vec::new();
    if published.is_empty() {
        return Ok(vec![format!(
            "{PROTOCOL_SUITE} names no case; this check cannot state that the milestones \
             partition it and therefore does not"
        )]);
    }
    let lists = match engines::milestone_lists(tracked, &mut read)? {
        Ok(lists) => lists,
        Err(problem) => return Ok(vec![problem.to_string()]),
    };
    for manifest in manifests {
        let engine = manifest.name.as_str();
        let partition = match lists.select(engine, &mut read)? {
            Ok(partition) => partition,
            Err(problem) => {
                violations.push(problem.to_string());
                continue;
            },
        };
        if partition.current > partition.counts.len() || partition.through(partition.current) == 0 {
            violations.push(format!(
                "engines/{engine}/milestones/CURRENT must select a nonempty cumulative suite"
            ));
        }
    }
    violations.extend(membership_violations(&published, &lists));
    Ok(violations)
}

fn membership_violations(
    published: &BTreeSet<String>,
    lists: &engines::MilestoneLists,
) -> Vec<String> {
    let mut violations = Vec::new();
    let directory = engines::MILESTONES;
    let mut claimed: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (milestone, source) in (1_usize..).zip(&lists.sources) {
        for id in engines::milestone_entries(source) {
            claimed.entry(id.to_owned()).or_default().push(milestone);
        }
    }
    for (id, milestones) in &claimed {
        if milestones.len() > 1 {
            violations.push(format!(
                "{directory}: `{id}` appears {count} times ({named}) and must appear once",
                count = milestones.len(),
                named = milestones
                    .iter()
                    .map(|milestone| format!("M{milestone}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    for id in claimed.keys().filter(|id| !published.contains(*id)) {
        violations.push(format!(
            "{directory}: `{id}` is named by a milestone but is not \
             published in {PROTOCOL_SUITE}"
        ));
    }
    for id in published.difference(&claimed.keys().cloned().collect()) {
        violations.push(format!(
            "{directory}: `{id}` is published in {PROTOCOL_SUITE} and named by no milestone"
        ));
    }
    violations
}

/// Hold prose census counts to the generated summary.
fn census_figure_violations(root: &Path, files: &[PathBuf]) -> io::Result<Vec<String>> {
    let summary = fs::read_to_string(root.join(CENSUS_SUMMARY))?;
    let (counts, total) = census_counts(&summary);
    if counts.is_empty() || total == 0 {
        return Ok(vec![format!(
            "{CENSUS_SUMMARY} carries no census counts; this check cannot state that the \
             documents agree with it and therefore does not"
        )]);
    }
    let known: BTreeSet<u64> = counts
        .values()
        .copied()
        .chain(core::iter::once(total))
        .collect();

    let mut violations = Vec::new();
    for file in files {
        let relative = shared::repository_path(file, root)?;
        let prose =
            file.extension().is_some_and(|extension| extension == "md") || relative == "Justfile";
        if !prose || relative == CENSUS_SUMMARY {
            continue;
        }
        let Ok(source) = fs::read_to_string(file) else {
            continue;
        };
        let lines: Vec<&str> = source.lines().collect();
        for (number, line) in (1_usize..).zip(lines.iter().copied()) {
            for (kind, expected) in &counts {
                let Some(at) = line.find(&format!("census {kind}")) else {
                    continue;
                };

                let tail = line
                    .get(at..)
                    .and_then(|value| value.strip_prefix("census "))
                    .unwrap_or_default();
                let stop = tail.find("census ").unwrap_or(tail.len());
                for figure in figures(tail.get(..stop).unwrap_or(tail)) {
                    if figure >= MIN_CENSUS_FIGURE && figure != *expected {
                        violations.push(format!(
                            "{relative}:{number}: names the `{kind}` census and states \
                             {figure}; it produced {expected} ({CENSUS_SUMMARY})"
                        ));
                    }
                }
            }

            let mut stated = request_figures(line);
            if let Some(next) = lines.get(number) {
                let joined = format!("{line} {next}");
                let alone = request_figures(next);
                let hidden: Vec<u64> = request_figures(&joined)
                    .into_iter()
                    .filter(|figure| !stated.contains(figure) && !alone.contains(figure))
                    .collect();
                stated.extend(hidden);
            }
            for figure in stated {
                if !known.contains(&figure) {
                    violations.push(format!(
                        "{relative}:{number}: states {figure} request(s); no census produced \
                         that many and the total is {total} ({CENSUS_SUMMARY})"
                    ));
                }
            }
        }
    }
    Ok(violations)
}

fn census_counts(summary: &str) -> (BTreeMap<String, u64>, u64) {
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut total = 0_u64;
    for line in summary.lines() {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let [_, name, count, ..] = cells.as_slice() else {
            continue;
        };
        let Ok(value) = count.trim_matches('*').replace(',', "").parse::<u64>() else {
            continue;
        };
        if let Some(kind) = name
            .strip_prefix('`')
            .and_then(|rest| rest.strip_suffix('`'))
        {
            counts.insert(kind.to_owned(), value);
        } else if name.trim_matches('*') == "Total" {
            total = value;
        }
    }
    (counts, total)
}

/// Every integer written on a line, comma grouping allowed.
fn figures(line: &str) -> Vec<u64> {
    line.split(|c: char| !c.is_ascii_digit() && c != ',')
        .filter_map(figure)
        .collect()
}

/// Decimal figures in prose can contain thousands separators.
fn figure(text: &str) -> Option<u64> {
    match text.replace(',', "").parse::<u64>() {
        Ok(value) => Some(value),
        Err(_) => None,
    }
}

/// The phrasings a line writes a census count in.
///
/// `request` is the plain one.
/// The other three name the same count in an attributive position — "the 122,199-request census", "the 122,199-case censuses", "all 122,199 census requests" — and had been escaping this check entirely, which is how nine documents kept a superseded total through a census that grew.
/// They do not overlap: the digits before a hyphenated marker stop at the hyphen, so the plain marker reads nothing there, and the same is true of the word before `census`.
///
/// A bare `case` is deliberately not one of them.
/// "Eighty-nine conformance cases" is a different count that this repository writes beside census figures constantly, and a check that read it as one would report a violation for every sentence that mentions both.
const CENSUS_MARKERS: [&str; 4] = ["request", "-request", "-case", "census request"];

/// Every integer a line writes as a count of census requests.
///
/// Only four digits and up, because a sentence naming three requests is describing an example rather than quoting a census.
fn request_figures(line: &str) -> Vec<u64> {
    let mut found: Vec<(usize, u64)> = Vec::new();
    for marker in CENSUS_MARKERS {
        for (at, _) in line.match_indices(marker) {
            let whole = line.get(..at).unwrap_or("");
            let before = if marker.starts_with('-') {
                whole
            } else {
                whole.trim_end()
            };
            let digits = before
                .rsplit(|c: char| !c.is_ascii_digit() && c != ',')
                .next()
                .unwrap_or_default();
            if let Some(value) = figure(digits).filter(|&n| n >= MIN_REQUEST_FIGURE) {
                found.push((at, value));
            }
        }
    }

    found.sort_unstable();
    let mut figures: Vec<u64> = Vec::new();
    for (_, value) in found {
        if !figures.contains(&value) {
            figures.push(value);
        }
    }
    figures
}

/// The workflow whose jobs a merge is held to.
const CI_WORKFLOW: &str = ".github/workflows/ci.yml";

/// The project aggregate whose success the required status bridge preserves.
const REQUIRED_JOB: &str = "ci-required";

/// Follow the Linux result through both mandatory status checks.
fn ci_required_violations(root: &Path) -> io::Result<Vec<String>> {
    let source = fs::read_to_string(root.join(CI_WORKFLOW))?;
    Ok(ci_job_violations(&source))
}

fn ci_job_violations(source: &str) -> Vec<String> {
    let workflow = Workflow::parse(source);
    let [linux, aggregate, bridge] = workflow.jobs() else {
        return vec![format!(
            "{CI_WORKFLOW}: expected one Linux job and two status checks"
        )];
    };
    let mut violations = Vec::new();
    if linux.name() != "linux"
        || linux.field("runs-on") != Some("ubuntu-latest")
        || linux.field("if").is_some()
        || linux.field("strategy").is_some()
        || linux.field("continue-on-error").is_some()
        || !linux.steps().iter().any(|step| {
            step.value("run").as_deref() == Some("just ci")
                && step.value("if").is_none()
                && step.value("continue-on-error").is_none()
                && step.value("uses").is_none()
        })
    {
        violations.push(format!(
            "{CI_WORKFLOW}: Linux must run `just ci` unconditionally"
        ));
    }
    for (job, name, dependency) in [
        (aggregate, REQUIRED_JOB, "linux"),
        (bridge, "required", REQUIRED_JOB),
    ] {
        if !requires_success(job, name, dependency) {
            violations.push(format!(
                "{CI_WORKFLOW}: `{name}` must always require the success of `{dependency}`"
            ));
        }
    }
    violations
}

fn requires_success(job: &Job<'_>, name: &str, dependency: &str) -> bool {
    if job.name() != name
        || job.field("name") != Some(name)
        || job.field("if") != Some("always()")
        || job.field("continue-on-error").is_some()
        || job.field("strategy").is_some()
        || job.needs() != [dependency]
    {
        return false;
    }
    let [step] = job.steps() else {
        return false;
    };
    step.value("if").is_none()
        && step.value("continue-on-error").is_none()
        && step.value("uses").is_none()
        && step.value("RESULTS").as_deref() == Some("${{ toJSON(needs.*.result) }}")
        && step.value("run").as_deref()
            == Some(concat!(
                "echo \"${RESULTS}\"\n",
                "jq -e 'length == 1 and all(.[]; . == \"success\")' <<< \"${RESULTS}\""
            ))
}

/// The recipes every engine is run through, whichever engine it is.
///
/// The optional sweep checks installed tools and the milestone runner checks each selected suite.
/// The census compares a reference implementation with the sample engine.
const ENGINE_RECIPES: [&str; 4] = [
    "_conform-engines",
    "_engine-milestone",
    "census-engine",
    engines::SAMPLE.build,
];

/// Follow the two calls from an engine gate to the shared conformance runner.
fn runs_engine_suite(justfile: &str, manifest: &Manifest) -> bool {
    let body = |header: &str| {
        justfile
            .lines()
            .skip_while(|line| *line != header)
            .skip(1)
            .take_while(|line| line.starts_with(' '))
            .map(str::trim)
            .filter(|line| !line.starts_with('#'))
            .collect::<Vec<_>>()
    };
    let name = &manifest.name;
    let gate = body(&format!("{}:", manifest.gate));
    let milestone = body(&format!("{name}-milestone m: {}", manifest.test));
    let runner = body("_engine-milestone engine m: _target-dir");
    gate == [format!("just {name}-milestone current")]
        && milestone == [format!("just _engine-milestone {name} {{{{ quote(m) }}}}")]
        && runner
            == ["cargo run --quiet -p xtask -- engine-milestone {{ quote(engine) }} {{ quote(m) }}"]
}

/// Require every engine's manifest to name what the tree holds.
///
/// Each stage must require the declared gate as a dependency of its recipe.
/// The locale balance is held here too: the Rust sample engine reads `en`, so some reference engine has to read `ja`, or one of the two hand transcriptions of Appendices B through E is read by nothing.
/// `read` reads one tracked file: the checkout's in the gate, a fixture's in a test.
fn manifest_violations(
    manifests: &[Manifest],
    justfile: &str,
    mut read: impl FnMut(&str) -> io::Result<String>,
) -> io::Result<Vec<String>> {
    let recipes = justfile_recipes(justfile);
    let mut violations = Vec::new();
    for recipe in ENGINE_RECIPES {
        if !recipes.contains(recipe) {
            violations.push(format!(
                "Justfile: has no `{recipe}` recipe, which every engine is run through"
            ));
        }
    }
    for manifest in manifests {
        let relative = format!("engines/{}/engine.toml", manifest.name);
        for (role, recipe) in manifest.recipes() {
            if !recipes.contains(recipe) {
                violations.push(format!(
                    "{relative}: names `{recipe}` as its {role} recipe, and the Justfile has no \
                     such recipe"
                ));
            }
        }
        if recipes.contains(&manifest.gate) && !runs_engine_suite(justfile, manifest) {
            violations.push(format!(
                "{relative}: `{}` must run its own tests and cumulative suite",
                manifest.gate
            ));
        }
        let stage = &manifest.verification_stage;
        let header = format!("{stage}:");
        if !justfile.lines().any(|line| {
            line.split('#')
                .next()
                .and_then(|code| code.strip_prefix(&header))
                .is_some_and(|dependencies| {
                    dependencies
                        .split_whitespace()
                        .any(|name| name == manifest.gate)
                })
        }) {
            violations.push(format!(
                "{relative}: `{stage}` must require `{}` in the Justfile",
                manifest.gate
            ));
        }
    }
    violations.extend(locale_violations(manifests, &mut read)?);
    Ok(violations)
}

/// Require every transcription a manifest states to be the one its build embeds, and both transcriptions to be read.
fn locale_violations(
    manifests: &[Manifest],
    mut read: impl FnMut(&str) -> io::Result<String>,
) -> io::Result<Vec<String>> {
    let mut violations = Vec::new();
    let sample = engines::SAMPLE;
    match sample.locale(&mut read)? {
        Ok(locale) if locale == sample.reads => {},
        Ok(locale) => violations.push(format!(
            "{files}: the Rust sample engine is generated from the `{found}` transcription; it \
             reads `{reads}`, and the reference engines' manifests are balanced against that",
            files = sample.files.join(", "),
            found = locale.code(),
            reads = sample.reads.code()
        )),
        Err(problem) => violations.push(problem.to_string()),
    }
    for manifest in manifests {
        let relative = format!("engines/{}/engine.toml", manifest.name);
        let mut held = |site: &str, declared: Locale, what: &str| -> io::Result<Option<String>> {
            Ok(match engines::site_locale(site, &read(site)?) {
                Ok(built) if built == declared => None,
                Ok(built) => Some(format!(
                    "{relative}: {what} `{declared}`, and {site}, the build it names, embeds \
                     `{built}`",
                    declared = declared.code(),
                    built = built.code()
                )),
                Err(problem) => Some(problem.to_string()),
            })
        };
        violations.extend(held(&manifest.reads_site, manifest.reads, "reads")?);
        for locale in &manifest.cross_checks {
            violations.extend(held(&manifest.cross_check_site, *locale, "cross-checks")?);
        }
    }
    if !manifests
        .iter()
        .any(|manifest| manifest.reads == Locale::Japanese)
    {
        violations.push(
            "engines/: no engine.toml reads `ja`; the Rust sample engine reads `en`, so the \
             Japanese transcription of Appendices B through E would be read by nothing"
                .to_owned(),
        );
    }
    Ok(violations)
}

/// Name every recipe that no other recipe, workflow, hook, manifest, script, or guide names.
///
/// `read` reads one tracked file: the checkout's in the gate, a fixture's in a test.
fn unused_recipe_violations(
    tracked: &[String],
    mut read: impl FnMut(&str) -> io::Result<String>,
) -> io::Result<Vec<String>> {
    let justfile = read("Justfile")?;
    let mut unused = justfile_recipes(&justfile);
    let mut open = "";
    for line in justfile.lines().map(uncommented) {
        let runs = match line.split_once(':') {
            Some((header, dependencies)) if !line.starts_with(' ') => {
                open = words(header).find(|word| !word.is_empty()).unwrap_or("");
                dependencies
            },
            _ => line,
        };
        for word in words(runs).filter(|word| *word != open) {
            unused.remove(word);
        }
    }
    for path in tracked.iter().filter(|path| runs_recipes(path)) {
        for word in words(shipped(path, &read(path)?)) {
            unused.remove(word);
        }
    }
    Ok(unused
        .into_iter()
        .map(|recipe| {
            format!(
                "Justfile: no recipe, workflow, hook, manifest, script, or guide names `{recipe}`"
            )
        })
        .collect())
}

/// The runs of characters in `source` that a recipe's name can hold.
fn words(source: &str) -> impl Iterator<Item = &str> {
    source.split(|character: char| !character.is_ascii_alphanumeric() && !"-_".contains(character))
}

/// `line` up to its comment, which a `#` opens at the start of a word outside quotes.
fn uncommented(line: &str) -> &str {
    let mut quote = None;
    let mut before = ' ';
    for (index, character) in line.char_indices() {
        if let Some(open) = quote {
            quote = (open != character).then_some(open);
        } else if character == '#' && before.is_whitespace() {
            return line.get(..index).unwrap_or(line);
        } else {
            quote = "'\"".contains(character).then_some(character);
        }
        before = character;
    }
    line
}

/// `source` up to its first test when `path` is a Rust file, because a fixture runs no recipe.
fn shipped<'a>(path: &str, source: &'a str) -> &'a str {
    if Path::new(path)
        .extension()
        .is_none_or(|extension| extension != "rs")
    {
        return source;
    }
    source
        .split_once("\n#[cfg(test)]\n")
        .map_or(source, |(shipped, _)| shipped)
}

/// Release notes may name recipes that an earlier version used.
fn runs_recipes(path: &str) -> bool {
    [".md", ".ml", ".rs", ".sh", ".toml", ".yaml", ".yml"]
        .iter()
        .any(|suffix| path.ends_with(suffix))
        && !path.split('/').any(|part| part == "tests")
        && path != "CHANGELOG.md"
        && !["docs/adr/", "spec/"]
            .iter()
            .any(|directory| path.starts_with(directory))
}

/// Every recipe a `Justfile` defines, by name.
///
/// A recipe opens at the first column with its name, its parameters and a colon.
/// A line that opens with a name and reaches `:=` first assigns a variable instead, and so does `set` or `export`.
fn justfile_recipes(source: &str) -> BTreeSet<String> {
    let mut recipes = BTreeSet::new();
    for line in source.lines() {
        let line = line.strip_prefix('@').unwrap_or(line);
        if !line.starts_with(|character: char| character.is_ascii_alphabetic() || character == '_')
        {
            continue;
        }
        let Some((_, tail)) = line.split_once(':') else {
            continue;
        };
        if tail.starts_with('=') {
            continue;
        }
        recipes.insert(
            line.chars()
                .take_while(|character| {
                    character.is_ascii_alphanumeric() || "-_".contains(*character)
                })
                .collect(),
        );
    }
    recipes
}

/// Require the user-facing error-code reference and product literals to name the same set.
fn error_code_violations(root: &Path) -> io::Result<Vec<String>> {
    let mut code = BTreeSet::new();
    for directory in ["crates/jlreq-core/src", "crates/jlreq/src"] {
        for path in shared::rust_sources(&root.join(directory))? {
            let source = fs::read_to_string(path)?;
            code.extend(quoted_error_codes(&source, '"'));
        }
    }
    let reference = fs::read_to_string(root.join("docs/error-codes.md"))?;
    let documented = quoted_error_codes(&reference, '`');
    let mut violations = Vec::new();
    for missing in code.difference(&documented) {
        violations.push(format!(
            "docs/error-codes.md: missing product code `{missing}`"
        ));
    }
    for stale in documented.difference(&code) {
        violations.push(format!(
            "docs/error-codes.md: unknown product code `{stale}`"
        ));
    }
    Ok(violations)
}

/// The namespaces a product error code is in.
const CODE_NAMESPACES: [&str; 11] = [
    "input.",
    "style.",
    "compose.",
    "layout.",
    "option.",
    "font.",
    "document.",
    "limit.",
    "replay.",
    "shaping.",
    "bidi.",
];

/// Every product error code `source` states, as a literal delimited by `delimiter`.
///
/// The delimiter is doubled in the source — a Rust `"` or a Markdown backtick — so the
/// regions between the odd and even occurrences are the literals. An **escaped** delimiter
/// is not one of those occurrences, and a scan that counted it would invert the parity of every literal after it: the codes would silently stop being found, one file at a time,
/// with the gate still reporting that the reference and the product name the same set.
/// That is not hypothetical — `crates/jlreq/src/replay.rs` writes `\"` in its own tests, and the three codes it states were invisible to this check until the escape was handled here.
fn quoted_error_codes(source: &str, delimiter: char) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut current = String::new();
    let mut inside = false;
    let mut escaped = false;
    for character in source.chars() {
        if escaped {
            escaped = false;
            if inside {
                current.push(character);
            }
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if character != delimiter {
            if inside {
                current.push(character);
            }
            continue;
        }
        if inside {
            if CODE_NAMESPACES
                .iter()
                .any(|prefix| current.len() > prefix.len() && current.starts_with(prefix))
                && current
                    .chars()
                    .all(|each| each.is_ascii_lowercase() || ".-".contains(each))
            {
                found.insert(core::mem::take(&mut current));
            }
            current.clear();
        }
        inside = !inside;
    }
    found
}

fn declares(source: &str, section: &str, item: &str) -> bool {
    let mut selected = false;
    source
        .lines()
        .map(shared::before_comment)
        .map(str::trim)
        .any(|line| {
            if line.starts_with('[') {
                selected = line == section;
            }
            selected && line == item
        })
}

/// Check each package using the version Cargo selected for the workspace.
pub(crate) fn release_manifest_violations(root: &Path) -> io::Result<Vec<String>> {
    let version = crate::release::VERSION;
    let mut violations = Vec::new();
    let workspace = fs::read_to_string(root.join("Cargo.toml"))?;
    if !declares(
        &workspace,
        "[workspace.package]",
        &format!("version = \"{version}\""),
    ) {
        violations.push(format!(
            "Cargo.toml: the workspace must use version {version}"
        ));
    }
    let core = format!("jlreq-core = {{ version = \"{version}\", path = \"../jlreq-core\" }}");
    for package in crate::release::PRODUCTS {
        let manifest = format!("crates/{package}/Cargo.toml");
        let source = fs::read_to_string(root.join(&manifest))?;
        if !declares(&source, "[package]", "version.workspace = true") {
            violations.push(format!("{manifest}: inherit the workspace version"));
        }
        if package != "jlreq-core" && !declares(&source, "[dependencies]", &core) {
            violations.push(format!(
                "{manifest}: jlreq-core needs version {version} plus its local path"
            ));
        }
        if declares(&source, "[package]", "publish = false") {
            violations.push(format!("{manifest}: release packages must be publishable"));
        }
        for required in ["LICENSE-MIT", "LICENSE-APACHE", "README.md"] {
            if !source.contains(&format!("\"{required}\"")) {
                violations.push(format!("{manifest}: package include list omits {required}"));
            }
        }
    }

    Ok(violations)
}

/// Keep the manifests publishable and the release documents present.
pub(crate) fn release_ready_state_violations(root: &Path) -> io::Result<Vec<String>> {
    let mut violations = release_manifest_violations(root)?;
    let changelog = fs::read_to_string(root.join("CHANGELOG.md"))?;
    let headings = changelog
        .lines()
        .filter(|line| line.starts_with("## ["))
        .collect::<Vec<_>>();
    if !valid_release_headings(&headings) {
        violations.push(
            "CHANGELOG.md: start with [Unreleased] and list dated releases in descending version order"
                .to_owned(),
        );
    }
    for required in [
        "LICENSE-MIT",
        "LICENSE-APACHE",
        ".github/REPOSITORY-SETTINGS.md",
    ] {
        if !path_is_file(&root.join(required))? {
            violations.push(format!(
                "{required}: required release handoff file is missing"
            ));
        }
    }
    Ok(violations)
}

fn release_number(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.');
    let mut numbers = [0; 3];
    for field in &mut numbers {
        let text = parts.next()?;
        let Ok(value) = text.parse::<u64>() else {
            return None;
        };
        if value.to_string() != text {
            return None;
        }
        *field = value;
    }
    parts.next().is_none().then_some(numbers)
}

fn valid_release_headings(headings: &[&str]) -> bool {
    let ["## [Unreleased]", entries @ ..] = headings else {
        return false;
    };
    let history = match entries {
        [first, older @ ..] if is_initial_release_heading(first) => older,
        other => other,
    };
    let Some(mut upper) = release_number(crate::release::VERSION) else {
        return false;
    };
    for entry in history {
        let Some((number, date)) = entry
            .strip_prefix("## [")
            .and_then(|rest| rest.split_once("] - "))
        else {
            return false;
        };
        let Some(parsed) = release_number(number) else {
            return false;
        };
        if parsed >= upper || !crate::release::valid_date(date) {
            return false;
        }
        upper = parsed;
    }
    true
}

fn is_initial_release_heading(line: &str) -> bool {
    line.strip_prefix(&format!("## [{}] - ", crate::release::VERSION))
        .is_some_and(crate::release::valid_date)
}

pub(crate) fn path_is_file(path: &Path) -> io::Result<bool> {
    path_metadata_matches(path, fs::Metadata::is_file)
}

fn path_is_directory(path: &Path) -> io::Result<bool> {
    path_metadata_matches(path, fs::Metadata::is_dir)
}

fn path_metadata_matches(path: &Path, predicate: fn(&fs::Metadata) -> bool) -> io::Result<bool> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(predicate(&metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn tracked_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut documents = process::tracked_paths(root, &[])?
        .into_iter()
        .map(|path| root.join(path))
        .collect::<Vec<_>>();
    documents.sort();
    Ok(documents)
}

#[derive(Debug, PartialEq, Eq)]
struct Link {
    line: usize,
    target: String,
}

fn local_links(source: &str) -> Vec<Link> {
    matching_local_links(source, |_| true)
}

fn matching_local_links(source: &str, accepts: impl Fn(Option<(&str, &str)>) -> bool) -> Vec<Link> {
    let mut links = Vec::new();
    let mut fenced = false;
    for (number, line) in (1_usize..).zip(source.lines()) {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }

        let mut rest = line;
        while let Some((before, after_open)) = rest.split_once("](") {
            let Some((raw_target, after_close)) = after_open.split_once(')') else {
                break;
            };
            rest = after_close;
            let target = markdown_target(raw_target);
            if is_local_target(target) && accepts(Some((before, after_close))) {
                links.push(Link {
                    line: number,
                    target: target.to_owned(),
                });
            }
        }
        if let Some((label, raw_target)) = line.split_once("]:")
            && label.trim_start().starts_with('[')
        {
            let target = markdown_target(raw_target);
            if is_local_target(target) && accepts(None) {
                links.push(Link {
                    line: number,
                    target: target.to_owned(),
                });
            }
        }
    }
    links
}

fn markdown_target(raw: &str) -> &str {
    let trimmed = raw.trim_start();
    if let Some(opened) = trimmed.strip_prefix('<')
        && let Some((target, _)) = opened.split_once('>')
    {
        return target;
    }
    trimmed.split_ascii_whitespace().next().unwrap_or_default()
}

fn is_local_target(target: &str) -> bool {
    !target.is_empty()
        && !target.starts_with('#')
        && !target.starts_with("//")
        && !target.split_once(':').is_some_and(|(scheme, _)| {
            scheme.starts_with(|character: char| character.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || "+-.".contains(character))
        })
}

fn unresolved_link(root: &Path, document: &Path, target: &str) -> io::Result<Option<String>> {
    let path = target.split('#').next().unwrap_or(target);
    let path = path.split('?').next().unwrap_or(path);
    if path.is_empty() {
        return Ok(None);
    }
    let Some(parent) = document.parent() else {
        return Ok(Some("document has no parent directory".to_owned()));
    };
    let joined = parent.join(path);
    let canonical_target = match joined.canonicalize() {
        Ok(canonical) => canonical,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Some(format!("local link `{target}` does not resolve")));
        },
        Err(error) => return Err(error),
    };
    let canonical_root = root.canonicalize()?;
    if !canonical_target.starts_with(canonical_root) {
        return Ok(Some(format!(
            "local link `{target}` escapes the repository"
        )));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::{
        Link, PROTOCOL_SUITE, census_figure_violations, ci_job_violations, ci_required_violations,
        dune_targets, error_code_violations, external_json_import, figures, fuzz_target_violations,
        is_initial_release_heading, justfile_recipes, local_links, manifest_violations,
        milestone_partition_violations, quoted_error_codes, release_ready_state_violations,
        request_figures, shellcheck_violations, tracked_files, unresolved_link,
    };
    use crate::engines::{self, Locale, Manifest};
    use crate::shared;
    use crate::workflow::Workflow;
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    fn engine(name: &str, reads: Locale, cross_checks: Vec<Locale>) -> Manifest {
        Manifest {
            name: name.to_owned(),
            label: name.to_uppercase(),
            language: name.to_owned(),
            reads,
            reads_site: format!("engines/{name}/build"),
            cross_checks,
            cross_check_site: format!("engines/{name}/test"),
            toolchain: name.to_owned(),
            build: format!("{name}-build"),
            test: format!("{name}-test"),
            gate: format!("{name}-gate"),
            census: format!("census-{name}"),
            executable: format!("target/{name}"),
            verification_stage: "local-check".to_owned(),
        }
    }

    fn milestone_sources() -> BTreeMap<String, String> {
        [
            (
                PROTOCOL_SUITE.to_owned(),
                "{\"id\":\"a\"}\n{\"id\":\"b\"}\n{\"id\":\"c\"}\n".to_owned(),
            ),
            (
                "crates/jlreq-conformance/milestones/M1.ids".to_owned(),
                "a\n# comment\na\n\nb\nextra\n".to_owned(),
            ),
            (
                "crates/jlreq-conformance/milestones/M2.ids".to_owned(),
                "b\n".to_owned(),
            ),
            ("engines/a/milestones/CURRENT".to_owned(), "2\n".to_owned()),
            ("engines/b/milestones/CURRENT".to_owned(), "2\n".to_owned()),
        ]
        .into_iter()
        .collect()
    }

    fn milestone_manifests() -> [Manifest; 2] {
        [
            engine("a", Locale::Japanese, Vec::new()),
            engine("b", Locale::English, Vec::new()),
        ]
    }

    fn fixture_source(sources: &BTreeMap<String, String>, path: &str) -> io::Result<String> {
        sources
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::other(format!("the fixture holds no {path}")))
    }

    fn require(condition: bool, failure: String) -> io::Result<()> {
        if condition {
            Ok(())
        } else {
            Err(io::Error::other(failure))
        }
    }

    #[test]
    fn a_figure_is_read_whole_whether_or_not_it_is_comma_grouped() {
        assert_eq!(figures("| `tabs` | 31211 | 0 |"), vec![31_211, 0]);
        assert_eq!(figures("122,199 requests in all"), vec![122_199]);
        assert_eq!(figures("no digits here"), Vec::<u64>::new());

        assert_eq!(figures("1,000 and 2,000"), vec![1_000, 2_000]);
    }

    #[test]
    fn dune_generated_module_targets_include_interfaces() {
        assert_eq!(
            dune_targets(
                "; (targets ignored.ml)\n(rule\n (targets data.ml data.mli)\n (action (echo \"x\")))\n"
            ),
            ["data.ml".to_owned(), "data.mli".to_owned()]
                .into_iter()
                .collect()
        );
    }

    #[test]
    fn racket_strictness_reads_code_and_not_prose() {
        let source = concat!(
            "#lang typed/racket/base\n",
            "; (set! ignored 1)\n",
            "(define text \"list-ref cast require/typed\")\n",
            "#;(set! omitted 1)\n",
            "(require \"json.rkt\")\n",
            "(set! active (list-ref values 0))\n",
        );
        let tokens = crate::comments::racket_tokens(source).expect("the fixture reads");
        let selected = tokens
            .iter()
            .filter(|(_, token)| matches!(*token, "set!" | "list-ref" | "cast" | "require/typed"))
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(selected, [(6, "set!"), (6, "list-ref")]);
        assert_eq!(external_json_import(&tokens), None);

        let external = crate::comments::racket_tokens("(require (only-in json read-json))\n")
            .expect("the fixture reads");
        assert_eq!(external_json_import(&external), Some(1));
    }

    #[test]
    fn only_a_count_of_requests_is_read_as_one() {
        assert_eq!(request_figures("122,199 requests in all"), vec![122_199]);
        assert_eq!(
            request_figures("31,211 request(s), 0 differing"),
            vec![31_211]
        );
        assert_eq!(
            request_figures(
                "`just census tabs` (31,211 requests) and `constructs` (20,102 requests)"
            ),
            vec![31_211, 20_102]
        );

        assert_eq!(request_figures("three requests"), Vec::<u64>::new());
        assert_eq!(request_figures("999 requests"), Vec::<u64>::new());

        assert_eq!(request_figures("122,199 cases"), Vec::<u64>::new());
        assert_eq!(
            request_figures("eighty-nine conformance cases"),
            Vec::<u64>::new()
        );

        assert_eq!(
            request_figures("the 125,373-request census observes no change"),
            vec![125_373]
        );
        assert_eq!(
            request_figures("the generated 125,373-case censuses"),
            vec![125_373]
        );
        assert_eq!(
            request_figures("all 125,373 census requests agree"),
            vec![125_373]
        );

        assert_eq!(
            request_figures("125,373 requests, and the 125,373-request census"),
            vec![125_373]
        );
    }

    #[test]
    fn checking_the_architecture_index_leaves_the_checkout_unchanged() {
        let index = shared::workspace_root()
            .expect("the workspace")
            .join("docs/adr/README.md");
        let before = fs::read_to_string(&index).expect("the checked-in index");
        let problems =
            super::run(&["--check-architecture-index".to_owned()]).expect("read the decisions");
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(
            fs::read_to_string(index).expect("the unchanged index"),
            before
        );
    }

    #[test]
    fn each_policy_summary_links_to_its_reading_and_both_indexes_cover_the_pair() -> io::Result<()>
    {
        let root = shared::workspace_root()?;
        let paths = tracked_files(&root)?;
        let names = |directory: &str| -> io::Result<BTreeSet<String>> {
            let base = root.join(directory);
            paths
                .iter()
                .filter(|path| {
                    path.parent() == Some(base.as_path())
                        && path.extension().is_some_and(|s| s == "md")
                        && path.file_name().is_some_and(|n| n != "README.md")
                })
                .map(|path| shared::repository_path(path, &base))
                .collect()
        };
        let summaries = names("docs/decisions")?;
        if summaries.is_empty() || summaries != names("docs/readings")? {
            return Err(io::Error::other(
                "expected a matching reading for every summary",
            ));
        }
        let targets = |document: &str| -> io::Result<BTreeSet<String>> {
            Ok(local_links(&fs::read_to_string(root.join(document))?)
                .into_iter()
                .map(|link| link.target)
                .collect())
        };
        let decisions = targets("docs/decisions/README.md")?;
        let readings = targets("docs/readings/README.md")?;
        let mut missing = Vec::new();
        for name in summaries {
            let path = format!("docs/decisions/{name}");
            if !targets(&path)?.contains(&format!("../readings/{name}")) {
                missing.push(format!("{path} does not link to its reading"));
            }
            if !decisions.contains(&name) {
                missing.push(format!("missing summary for {name}"));
            }
            if !readings.contains(&name) {
                missing.push(format!("missing reading for {name}"));
            }
        }
        if missing.is_empty() {
            Ok(())
        } else {
            Err(io::Error::other(missing.join("\n")))
        }
    }

    #[test]
    fn trace_generation_repairs_only_the_facade_copy() {
        let [[core, facade], [first, second]] = super::DUPLICATED;
        let scratch = crate::write::Scratch::new(
            "trace-reader",
            &[
                (core, "source"),
                (facade, "stale"),
                (first, "a"),
                (second, "b"),
            ],
        )
        .expect("a pair of readers");
        let root = scratch.path();
        let inspect = || super::duplicated_source_violations(root);
        let write = || {
            super::write_trace_support(root, &["--write-trace-support".to_owned()])
                .expect("a writable copy")
        };
        let read = |name: &str| fs::read(root.join(name)).expect("the reader");
        let issues = inspect().expect("both pairs exist");
        assert_eq!(issues.len(), 2);
        assert!(issues.iter().any(|issue| issue.contains("just generate")));
        super::write_trace_support(root, &["--write".to_owned()]).expect_err("unknown flag");
        assert_eq!(read(facade), b"stale");
        assert_eq!(write(), Vec::<String>::new());
        assert_eq!(read(facade), b"source");
        crate::write::remove_file(&root.join(facade)).expect("remove the copy");
        inspect().expect_err("missing copy");
        assert_eq!(write(), Vec::<String>::new());
        assert_eq!(write(), Vec::<String>::new());
        assert_eq!(read(facade), b"source");
        assert_eq!(read(core), b"source");
        assert_eq!(read(first), b"a");
        assert_eq!(read(second), b"b");
        assert_eq!(inspect().expect("both pairs exist").len(), 1);
    }

    #[test]
    fn each_parser_requires_its_own_seed_directory() {
        let fixture = crate::write::Scratch::new(
            "parser-seed-directory",
            &[
                ("fuzz/fuzz_targets/rust_source.rs", ""),
                ("fuzz/fuzz_targets/workflow.rs", ""),
                (
                    "fuzz/Cargo.toml",
                    "name = \"rust_source\"\nname = \"workflow\"\n",
                ),
                (
                    "Justfile",
                    "just _fuzz-target rust_source 30\njust _fuzz-target workflow 30\n",
                ),
                (super::EXTENDED_FUZZ, "- rust_source\n- workflow\n"),
                ("CONTRIBUTING.md", "the two separate nightly harnesses"),
                ("fuzz/seeds/rust_source/file.rs.in", "fn main() {}"),
            ],
        )
        .expect("parser fixtures");
        let inspect =
            || super::fuzz_harness_violations(fixture.path()).expect("check the harnesses");
        assert_eq!(inspect(), ["fuzz/seeds/workflow/ does not exist"]);
        crate::write::file(
            &fixture.path().join("fuzz/seeds/workflow/job.yml.in"),
            b"jobs:\n",
        )
        .expect("workflow seed");
        assert_eq!(inspect(), Vec::<String>::new());
    }

    #[test]
    fn every_fuzz_harness_is_one_harness_everywhere_it_is_named() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        let violations =
            super::fuzz_harness_violations(&root).expect("the fuzz directory is readable");
        assert!(
            violations.is_empty(),
            "a fuzz harness is named in one place and not another: {violations:?}"
        );
    }

    #[test]
    fn each_fuzz_campaign_runs_every_harness() {
        let justfile = "fuzz-check:\n    just _fuzz-target one 30\n";
        let workflow = "        target:\n          - one\n";
        assert_eq!(
            super::campaigns_without("one", justfile, workflow),
            Vec::<String>::new()
        );
        assert_eq!(
            super::campaigns_without("on", justfile, workflow),
            [
                "Justfile: `fuzz-check` does not run `on` for 30 seconds",
                ".github/workflows/fuzz-scheduled.yml: the matrix does not name `on`",
            ]
        );
    }

    #[test]
    fn cargo_example_names_are_unique_across_packages() {
        let files = [
            "archive/examples/shared.rs",
            "crates/a/Cargo.toml",
            "crates/a/examples/shared.rs",
            "crates/b/Cargo.toml",
            "crates/b/examples/shared/main.rs",
            "crates/b/examples/unique.rs",
        ]
        .map(str::to_owned);
        let found = super::example_target_violations(&files, |_| {
            Ok(
                "name = \"before-any-table\"\n[package]\nname = \"not-an-example\"\n[[example]]\nname = \"declared\"\n"
                    .to_owned(),
            )
        })
        .expect("the fixture manifests are readable");
        assert_eq!(
            found,
            [
                "Cargo example target `declared` is emitted by crates/a, crates/b; example target names must be workspace-unique",
                "Cargo example target `shared` is emitted by crates/a, crates/b; example target names must be workspace-unique",
            ]
        );

        let unread = std::panic::catch_unwind(|| {
            super::example_target_violations(&["crates/a/Cargo.toml".to_owned()], |_| {
                Err(io::Error::new(io::ErrorKind::InvalidData, "unreadable"))
            })
        });
        match unread {
            Ok(Err(error)) => assert_eq!(error.kind(), io::ErrorKind::InvalidData),
            Ok(Ok(values)) => panic!("the read error became {values:?}"),
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }

    #[test]
    fn option_codes_belong_to_the_error_catalogue() {
        let source = r#""option." "option.region-extent" "option.font-size""#;
        let expected = BTreeSet::from([
            "option.region-extent".to_owned(),
            "option.font-size".to_owned(),
        ]);
        assert_eq!(quoted_error_codes(source, '"'), expected);
        assert_eq!(
            quoted_error_codes("`option.` `option.region-extent` `option.font-size`", '`'),
            expected
        );
    }

    #[test]
    fn trace_namespace_prefixes_are_distinct_from_product_codes() {
        let source = r#""layout." "input." "input.invalid-table-anchor""#;
        let found = quoted_error_codes(source, '"');
        assert_eq!(found.len(), 1);
        assert!(found.contains("input.invalid-table-anchor"));
    }

    #[test]
    fn an_escaped_delimiter_does_not_hide_every_code_after_it() {
        let source = r#"
            let a = "layout.overfull";
            let quoted = "he said \"hello\"";
            let b = "document.invalid-span-range";
        "#;
        let found = quoted_error_codes(source, '"');
        assert!(found.contains("layout.overfull"), "{found:?}");
        assert!(
            found.contains("document.invalid-span-range"),
            "a code after an escaped quote is still a code: {found:?}"
        );
        assert_eq!(found.len(), 2, "{found:?}");

        let reference = "| `layout.overfull` | … |\n| `document.invalid-span-range` | … |";
        assert_eq!(quoted_error_codes(reference, '`'), found);

        assert!(quoted_error_codes("\"Noto Sans JP\"", '"').is_empty());
        assert!(quoted_error_codes("\"layout.Overfull\"", '"').is_empty());
    }

    #[test]
    fn shellcheck_refuses_unlisted_stale_or_nonliteral_script_arguments() {
        let checked = vec!["scripts/checked.sh".to_owned()];
        let recipe = "shellcheck:\n    shellcheck scripts/checked.sh\n";
        assert_eq!(
            shellcheck_violations(&checked, recipe),
            Vec::<String>::new()
        );
        let introduced = vec![
            "scripts/checked.sh".to_owned(),
            "scripts/unlisted.sh".to_owned(),
        ];
        let findings = shellcheck_violations(&introduced, recipe);
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains("scripts/unlisted.sh"))
        );
        assert_eq!(
            shellcheck_violations(
                &introduced,
                "shellcheck:\n    shellcheck scripts/checked.sh scripts/unlisted.sh\n"
            ),
            Vec::<String>::new()
        );
        for refused in [
            "shellcheck:\n    shellcheck scripts/checked.sh scripts/stale.sh\n",
            "shellcheck:\n    shellcheck scripts/checked.sh scripts/checked.sh\n",
            "shellcheck:\n    shellcheck scripts/*.sh\n",
            "shellcheck:\n    -shellcheck scripts/checked.sh\n",
            "shellcheck:\n    shellcheck scripts/checked.sh || true\n",
            "# shellcheck:\n    shellcheck scripts/checked.sh\n",
            "",
        ] {
            assert!(
                !shellcheck_violations(&checked, refused).is_empty(),
                "{refused}"
            );
        }
    }

    #[test]
    fn the_documents_state_the_figures_the_census_produced() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        let files = tracked_files(&root).expect("the index is readable");
        let violations = census_figure_violations(&root, &files)
            .expect("the summary and documents are readable");
        assert!(
            violations.is_empty(),
            "a document states a census figure the census did not produce: {violations:?}"
        );
    }

    const GITHUB: &str = "https://github.com/";

    fn tracked_rust_sources(root: &Path) -> io::Result<Vec<PathBuf>> {
        let mut files = tracked_files(root)?;
        files.retain(|file| file.extension().is_some_and(|extension| extension == "rs"));
        Ok(files)
    }

    /// Every address under which a source links to this repository.
    /// The W3C keeps the specification in a repository with the same name.
    fn own_addresses(source: &str) -> BTreeSet<String> {
        source
            .split(GITHUB)
            .skip(1)
            .filter_map(|link| link.split_once('/'))
            .filter(|(account, name)| *account != "w3c" && name.starts_with("jlreq"))
            .map(|(account, _)| format!("{GITHUB}{account}/jlreq"))
            .collect()
    }

    #[test]
    fn a_link_to_the_specification_names_another_repository() {
        let source =
            format!("[issue]({GITHUB}w3c/jlreq/issues/15) [record]({GITHUB}former/jlreq/blob)");
        assert_eq!(
            own_addresses(&source),
            BTreeSet::from([format!("{GITHUB}former/jlreq")])
        );
    }

    #[test]
    fn code_links_to_this_repository_by_its_manifest_address() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        let mut files = tracked_rust_sources(&root).expect("the index is readable");
        files.push(root.join("scripts").join("finalize-release.sh"));
        let mut addresses = BTreeSet::new();
        for file in files {
            let source = fs::read_to_string(&file).expect("the source is readable");
            addresses.extend(own_addresses(&source));
        }
        assert_eq!(
            addresses,
            BTreeSet::from([env!("CARGO_PKG_REPOSITORY").to_owned()])
        );
    }

    /// The lines with a link that opens the front page of this repository.
    fn front_page_links(source: &str) -> Vec<usize> {
        (1_usize..)
            .zip(source.lines())
            .filter(|(_, line)| {
                line.split(env!("CARGO_PKG_REPOSITORY"))
                    .skip(1)
                    .any(|rest| {
                        rest.strip_prefix('/')
                            .is_none_or(|page| !page.starts_with(char::is_alphanumeric))
                    })
            })
            .map(|(number, _)| number)
            .collect()
    }

    #[test]
    fn a_link_without_a_page_opens_the_front_page() {
        let address = env!("CARGO_PKG_REPOSITORY");
        let source = format!(
            "[page]({address}/blob/main/README.md)\n[bare]({address})\n\
             [slash]({address}/)\n[section]({address}#contact)\n"
        );
        assert_eq!(front_page_links(&source), [2, 3, 4]);
    }

    #[test]
    fn source_links_open_a_page_below_the_front_page() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        let mut links = Vec::new();
        for file in tracked_rust_sources(&root).expect("the index is readable") {
            let source = fs::read_to_string(&file).expect("the source is readable");
            for line in front_page_links(&source) {
                links.push((file.clone(), line));
            }
        }
        assert_eq!(links, []);
    }

    #[test]
    fn the_mutation_tool_comes_from_its_current_repository() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        let script = fs::read_to_string(root.join("scripts").join("install-rust-mutants.sh"))
            .expect("the script is readable");
        let source = script
            .split_once("--git ")
            .and_then(|(_, rest)| rest.split_whitespace().next());
        assert_eq!(source, Some("https://github.com/34dipity/njutest"));
    }

    #[test]
    fn local_links_ignore_external_anchors_and_fenced_examples() {
        let source = "[local](../README.md) [web](https://example.com) [part](#part)\n\
                      [guide]: ../CONTRIBUTING.md \"title\"\n\
                      ```md\n[example](missing.md)\n```\n";
        assert_eq!(
            local_links(source),
            vec![
                Link {
                    line: 1,
                    target: "../README.md".to_owned(),
                },
                Link {
                    line: 2,
                    target: "../CONTRIBUTING.md".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn a_missing_target_is_rejected_but_a_fragment_on_an_existing_file_is_not() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root");
        let document = root.join("docs").join("design").join("api-spine.md");
        assert!(matches!(
            unresolved_link(root, &document, "../../missing.md"),
            Ok(Some(_))
        ));
        assert!(matches!(
            unresolved_link(root, &document, "../../README.md#usage"),
            Ok(None)
        ));
    }

    fn check_release_history(root: &Path, version: &str) {
        let history = root.join("CHANGELOG.md");
        let current = format!("## [{version}] - 2026-12-31");
        let earlier = "## [0.0.12] - 2026-12-30\n## [0.0.9] - 2026-12-29";
        let check_headings = |entries: &str| {
            let notes = format!("## [Unreleased]\n\n{entries}\n");
            crate::write::file(&history, notes.as_bytes()).expect("write release notes");
            release_ready_state_violations(root)
                .expect("check release notes")
                .is_empty()
        };
        assert!(check_headings(earlier));
        assert!(check_headings(&format!("{current}\n{earlier}")));
        for invalid in [
            format!("{current}\n{current}"),
            format!("{earlier}\n{current}"),
            format!("{current}\n## [Unreleased]"),
            format!("{current}\n## [0.0.8] - 2026-02-29"),
            format!("{current}\n## [0.0.08] - 2026-12-01"),
            format!("{current}\n## [0.0] - 2026-12-01"),
            format!("## [{version}.1] - 2026-12-31"),
        ] {
            assert!(!check_headings(&invalid), "{invalid}");
        }
        assert!(check_headings(""));
    }

    #[test]
    fn products_inherit_the_candidate_and_require_the_local_core() {
        let version = env!("CARGO_PKG_VERSION");
        let workspace = format!("[workspace.package]\nversion = \"{version}\"");
        let package = "[package]\nversion.workspace = true\ninclude = [\"LICENSE-MIT\", \"LICENSE-APACHE\", \"README.md\"]";
        let consumer = format!(
            "{package}\n[dependencies]\njlreq-core = {{ version = \"{version}\", path = \"../jlreq-core\" }}"
        );
        let manifest = "crates/jlreq/Cargo.toml";
        let fixture = crate::write::Scratch::new(
            "release-manifests",
            &[
                ("Cargo.toml", &workspace),
                ("crates/jlreq-core/Cargo.toml", package),
                (manifest, &consumer),
                ("crates/jlreq-conformance/Cargo.toml", &consumer),
                ("CHANGELOG.md", "## [Unreleased]"),
                (".github/REPOSITORY-SETTINGS.md", ""),
                ("LICENSE-MIT", ""),
                ("LICENSE-APACHE", ""),
            ],
        )
        .expect("make the manifest fixture");
        let root = fixture.path();
        let check = || release_ready_state_violations(root);
        assert_eq!(check().expect("read valid manifests"), Vec::<String>::new());
        let with_notes =
            |source: &str| format!("{} # local note", source.replace('\n', " # local note\n"));
        for (path, contents) in [("Cargo.toml", &workspace), (manifest, &consumer)] {
            crate::write::file(&root.join(path), with_notes(contents).as_bytes())
                .expect("write a commented manifest");
        }
        assert_eq!(
            check().expect("read the commented manifests"),
            Vec::<String>::new()
        );
        assert!(super::declares(
            "[package] # table\nname = \"a#b\" # note",
            "[package]",
            "name = \"a#b\""
        ));
        check_release_history(root, version);
        for changed in [
            consumer.replace("version.workspace", "rust-version.workspace"),
            consumer.replace(version, "0.0.0"),
            consumer.replace("[dependencies]", "[dev-dependencies]"),
            consumer.replace("jlreq-core =", "# jlreq-core ="),
            consumer.replace("[package]", "[package]\npublish = false # internal build"),
        ] {
            crate::write::file(&root.join(manifest), changed.as_bytes()).expect("write a manifest");
            assert!(
                check()
                    .expect("read changed manifests")
                    .iter()
                    .any(|error| error.starts_with(manifest))
            );
        }
        crate::write::file(&root.join(manifest), consumer.as_bytes()).expect("write a manifest");
        let misplaced = workspace.replace("[workspace.package]", "[workspace.metadata]");
        crate::write::file(&root.join("Cargo.toml"), misplaced.as_bytes())
            .expect("write a manifest");
        assert!(
            check()
                .expect("read changed manifests")
                .iter()
                .any(|error| error.starts_with("Cargo.toml"))
        );
    }

    #[test]
    fn a_finalized_initial_release_heading_has_one_exact_shape() {
        let version = env!("CARGO_PKG_VERSION");
        for date in ["2026-12-31", "2000-02-29", "2028-02-29"] {
            assert!(is_initial_release_heading(&format!(
                "## [{version}] - {date}"
            )));
        }
        for date in [
            "2026-8-28",
            "2026-02-29",
            "2100-02-29",
            "1999-12-31",
            "2026-04-31",
            "2026-00-03",
            "2026-12-00",
            "2026-12-31-01",
        ] {
            assert!(!is_initial_release_heading(&format!(
                "## [{version}] - {date}"
            )));
        }
        assert!(!is_initial_release_heading(&format!(
            "## [{version}.1] - 2026-12-31"
        )));
        assert!(!is_initial_release_heading(&format!(
            "## [{version}] 2026-08-28"
        )));
    }

    #[test]
    fn the_workspace_is_publishable_and_its_harnesses_and_codes_agree() {
        let root = shared::workspace_root().expect("the workspace root is locatable");
        for violations in [
            release_ready_state_violations,
            fuzz_target_violations,
            error_code_violations,
        ] {
            assert_eq!(
                violations(&root).map_err(|error| error.to_string()),
                Ok(Vec::new())
            );
        }
    }

    /// A job key, its `needs` list, and the lines that are neither.
    #[test]
    fn a_workflow_is_read_as_the_jobs_it_names_and_what_each_waits_for() {
        let source = concat!(
            "name: CI\n",
            "on:\n",
            "  push:\n",
            "    branches: [main]\n",
            "jobs:\n",
            "  fmt:\n",
            "    runs-on: ubuntu-latest\n",
            "    steps:\n",
            "      - run: just fmt-check\n",
            "  ci-required:\n",
            "    needs:\n",
            "      # the one that formats\n",
            "      - fmt\n",
            "    runs-on: ubuntu-latest\n",
            "    steps:\n",
            "      - run: echo ok\n",
        );
        let workflow = Workflow::parse(source);
        let jobs = workflow.jobs();
        assert_eq!(
            jobs.iter()
                .map(crate::workflow::Job::name)
                .collect::<Vec<_>>(),
            ["fmt", "ci-required"],
            "a step, a branch list and a `runs-on` are not jobs"
        );
        assert_eq!(jobs[0].line(), 6);
        let no_dependencies: [&str; 0] = [];
        assert_eq!(jobs[0].needs(), no_dependencies);
        assert_eq!(jobs[1].needs(), ["fmt"]);
    }

    /// Every check of the CI workflow reaches the required status bridge through the project aggregate.
    #[test]
    fn no_ci_job_reports_without_being_required() -> io::Result<()> {
        let root = shared::workspace_root()?;
        let violations = ci_required_violations(&root)?;
        require(violations.is_empty(), format!("{violations:#?}"))
    }

    #[test]
    fn both_status_checks_require_a_successful_linux_run() {
        let sound = concat!(
            "jobs:\n  linux:\n    runs-on: ubuntu-latest\n    steps:\n      - run: just ci\n",
            "  ci-required:\n    name: ci-required\n    if: always()\n    needs:\n      - linux\n",
            "    steps:\n      - name: Check Linux\n",
            "        env:\n          RESULTS: ${{ toJSON(needs.*.result) }}\n",
            "        run: |\n          echo \"${RESULTS}\"\n",
            "          jq -e 'length == 1 and all(.[]; . == \"success\")' <<< \"${RESULTS}\"\n",
            "  required:\n    name: required\n    if: always()\n    needs:\n      - ci-required\n",
            "    steps:\n      - name: Check aggregate\n",
            "        env:\n          RESULTS: ${{ toJSON(needs.*.result) }}\n",
            "        run: |\n          echo \"${RESULTS}\"\n",
            "          jq -e 'length == 1 and all(.[]; . == \"success\")' <<< \"${RESULTS}\"\n",
        );
        assert_eq!(ci_job_violations(sound), Vec::<String>::new());
        for (before, after) in [
            ("ubuntu-latest", "windows-latest"),
            ("    runs-on:", "    if: false\n    runs-on:"),
            ("    runs-on:", "    continue-on-error: true\n    runs-on:"),
            (
                "    runs-on:",
                "    strategy:\n      matrix:\n        os: [a, b]\n    runs-on:",
            ),
            ("just ci", "echo just ci"),
            ("just ci", "just ci || true"),
            ("just ci", "true"),
            ("      - run:", "      - if: false\n        run:"),
            (
                "      - run:",
                "      - continue-on-error: true\n        run:",
            ),
            ("name: ci-required", "name: skipped"),
            ("name: required", "name: other"),
            ("if: always()", "if: success()"),
            ("      - ci-required\n", "      - linux\n"),
            ("      - linux\n", "      - missing\n"),
            ("      - linux\n", ""),
            (
                "      - ci-required\n",
                "      - ci-required\n      - linux\n",
            ),
            ("length == 1 and ", ""),
            (". == \"success\"", ". == \"success\" or . == \"skipped\""),
            ("${{ toJSON(needs.*.result) }}", "${{ toJSON(needs) }}"),
            ("      - name:", "      - if: success()\n        name:"),
            (
                "      - name:",
                "      - continue-on-error: true\n        name:",
            ),
            ("  required:", "  another-aggregate:"),
        ] {
            let changed = sound.replacen(before, after, 1);
            assert!(
                !ci_job_violations(&changed).is_empty(),
                "accepted {before} => {after}"
            );
        }
        let orphan = format!("{sound}\n  unrequired:\n    steps:\n      - run: true\n");
        assert_ne!(ci_job_violations(&orphan), Vec::<String>::new());
    }

    /// A recipe is its name at the first column before a colon, and an assignment is not one.
    #[test]
    fn a_justfile_is_read_as_the_recipes_it_defines() {
        let source = concat!(
            "set shell := [\"sh\", \"-cu\"]\n",
            "export FLAGS := \"-D warnings\"\n",
            "engine := \"target\" / \"debug:x\"\n",
            "# comment: not a recipe\n",
            "default:\n",
            "    @just --list\n",
            "[private]\n",
            "_engine-milestone engine m: _target-dir\n",
            "mutants crate=\"\" shard=\"\":\n",
            "@quiet:\n",
            "census kind: (census-engine \"ocaml\" kind)\n",
        );
        let recipes: Vec<String> = justfile_recipes(source).into_iter().collect();
        assert_eq!(
            recipes,
            ["_engine-milestone", "census", "default", "mutants", "quiet"]
        );
    }

    #[test]
    fn a_recipe_that_nothing_names_is_a_violation() {
        let files = BTreeMap::from([
            (".github/workflows/ci.yml", "      - run: just ci\n"),
            (
                ".github/workflows/manual.yaml",
                "      - run: just by-dispatch\n",
            ),
            ("CHANGELOG.md", "Added `just stale`.\n"),
            ("CONTRIBUTING.md", "Run `just by-hand`.\n"),
            (
                "Justfile",
                concat!(
                    "# just stale\n",
                    "ci: check # not stale\n",
                    "check:\n",
                    "    # just stale\n",
                    "    sed 's/ #.*//' notes && just _each one\n",
                    "_each name:\n",
                    "    echo {{ name }}\n",
                    "by-dispatch:\n",
                    "    just check\n",
                    "by-hand:\n",
                    "    just check\n",
                    "by-program:\n",
                    "    just check\n",
                    "stale:\n",
                    "    just check || echo stale\n",
                ),
            ),
            ("docs/adr/stale.md", "The decision removed `just stale`.\n"),
            (
                "xtask/src/exhaustive.rs",
                concat!(
                    "fn run() { recipe(\"by-program\"); }\n",
                    "#[cfg(test)]\n",
                    "mod tests { const NAME: &str = \"stale\"; }\n",
                ),
            ),
            ("xtask/tests/tasks.rs", "const NAME: &str = \"stale\";\n"),
        ]);
        let tracked: Vec<String> = files.keys().map(|path| (*path).to_owned()).collect();
        let found = super::unused_recipe_violations(&tracked, |path| {
            files
                .get(path)
                .map(|source| (*source).to_owned())
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        });
        assert_eq!(
            found.map_err(|error| error.to_string()),
            Ok(vec![
                "Justfile: no recipe, workflow, hook, manifest, script, or guide names `stale`"
                    .to_owned()
            ])
        );
    }

    /// A fixture engine, and every way its manifest can name what the tree does not hold.
    #[test]
    fn a_manifest_names_recipes_a_stage_and_builds_the_tree_holds() -> io::Result<()> {
        let embed = |locale: &str| {
            (1..=6)
                .map(|table| format!("(embed \"spec/captured/table{table}.{locale}.tsv\")"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        for (table, file) in (1_usize..).zip(engines::SAMPLE.files.iter()) {
            files.insert(
                (*file).to_owned(),
                format!("//! - Source: `spec/captured/table{table}.en.tsv`\n"),
            );
        }
        files.insert("engines/a/build".to_owned(), embed("ja"));
        files.insert("engines/a/test".to_owned(), embed("en"));
        files.insert("engines/b/build".to_owned(), embed("ja"));
        files.insert("engines/b/test".to_owned(), embed("ja"));
        let read = |path: &str| {
            files
                .get(path)
                .cloned()
                .ok_or_else(|| io::Error::other(format!("the fixture holds no {path}")))
        };
        let justfile = "_conform-engines:\n_engine-milestone engine m:\ncensus-engine engine kind:\n\
                        a-build:\na-test:\na-gate:\ncensus-a kind:\nb-build:\nlocal-check: a-gate b-gateway\n";
        let manifests = [
            engine("a", Locale::Japanese, vec![Locale::English]),
            engine("b", Locale::English, vec![Locale::Japanese]),
        ];
        let found = manifest_violations(&manifests, justfile, read)?;
        let expected = [
            "Justfile: has no `_sample-engine` recipe, which every engine is run through",
            "engines/a/engine.toml: `a-gate` must run its own tests and cumulative suite",
            "engines/b/engine.toml: names `b-test` as its test recipe, and the Justfile has no such recipe",
            "engines/b/engine.toml: names `b-gate` as its gate recipe, and the Justfile has no such recipe",
            "engines/b/engine.toml: names `census-b` as its census recipe, and the Justfile has no such recipe",
            "engines/b/engine.toml: `local-check` must require `b-gate` in the Justfile",
            "engines/b/engine.toml: reads `en`, and engines/b/build, the build it names, embeds `ja`",
        ];
        require(found == expected, format!("{found:#?}"))?;

        let english = [engine("b", Locale::English, Vec::new())];
        let missing_stage = manifest_violations(&english, "b-gate:\n", read)?;
        require(
            missing_stage
                .iter()
                .any(|each| each.contains("`local-check` must require `b-gate`")),
            format!("{missing_stage:#?}"),
        )?;
        require(
            missing_stage
                .iter()
                .any(|each| each.contains("no engine.toml reads `ja`")),
            format!("{missing_stage:#?}"),
        )?;
        Ok(())
    }

    #[test]
    fn a_milestone_partition_is_exact() {
        let mut sources = milestone_sources();
        sources.insert("engines/a/milestones/CURRENT".to_owned(), "1\n".to_owned());
        let tracked = sources.keys().cloned().collect::<Vec<_>>();
        let manifests = milestone_manifests();
        let found = milestone_partition_violations(&tracked, &manifests, |path| {
            fixture_source(&sources, path)
        })
        .expect("the fixture is readable");
        assert_eq!(
            found,
            [
                "crates/jlreq-conformance/milestones: `a` appears 2 times (M1, M1) and must appear once",
                "crates/jlreq-conformance/milestones: `b` appears 2 times (M1, M2) and must appear once",
                "crates/jlreq-conformance/milestones: `extra` is named by a milestone but is not published in crates/jlreq-conformance/suite.ndjson",
                "crates/jlreq-conformance/milestones: `c` is published in crates/jlreq-conformance/suite.ndjson and named by no milestone",
            ]
        );
    }

    #[test]
    fn a_milestone_partition_rejects_an_empty_suite_and_a_gap() {
        let sources = milestone_sources();
        let tracked = sources.keys().cloned().collect::<Vec<_>>();
        let manifests = milestone_manifests();
        let empty = sources
            .iter()
            .map(|(path, source)| {
                (
                    path.clone(),
                    if path == PROTOCOL_SUITE {
                        String::new()
                    } else {
                        source.clone()
                    },
                )
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            milestone_partition_violations(&tracked, &manifests, |path| {
                fixture_source(&empty, path)
            })
            .expect("the empty-suite fixture is readable"),
            [
                "crates/jlreq-conformance/suite.ndjson names no case; this check cannot state that the milestones partition it and therefore does not"
            ]
        );

        let mut gap = sources;
        gap.remove("crates/jlreq-conformance/milestones/M2.ids");
        gap.insert(
            "crates/jlreq-conformance/milestones/M3.ids".to_owned(),
            "c\n".to_owned(),
        );
        gap.insert("engines/a/milestones/CURRENT".to_owned(), "3\n".to_owned());
        let gap_tracked = gap.keys().cloned().collect::<Vec<_>>();
        assert_eq!(
            milestone_partition_violations(&gap_tracked, &manifests, |path| {
                fixture_source(&gap, path)
            })
            .expect("the gap fixture is readable"),
            [
                "crates/jlreq-conformance/milestones/: the milestone files skip M2; the partition is M1 onward with no gap",
            ]
        );
    }

    #[test]
    fn a_milestone_partition_propagates_read_errors() {
        let sources = milestone_sources();
        let tracked = sources.keys().cloned().collect::<Vec<_>>();
        let manifest = [engine("a", Locale::Japanese, Vec::new())];
        let milestone_error = milestone_partition_violations(&tracked, &manifest, |path| {
            if path == PROTOCOL_SUITE {
                fixture_source(&sources, path)
            } else {
                Err(io::Error::other("unreadable milestone"))
            }
        })
        .expect_err("milestone discovery must propagate its read error");
        assert_eq!(milestone_error.to_string(), "unreadable milestone");

        let listing_error = milestone_partition_violations(&tracked, &manifest, |path| {
            if path == "crates/jlreq-conformance/milestones/M1.ids" {
                return Err(io::Error::other("unreadable listing"));
            }
            fixture_source(&sources, path)
        })
        .expect_err("partition comparison must propagate a listing error");
        assert_eq!(listing_error.to_string(), "unreadable listing");

        let mut reads = Vec::new();
        milestone_partition_violations(&tracked, &milestone_manifests(), |path| {
            if path.contains("/milestones/") {
                reads.push(path.to_owned());
            }
            fixture_source(&sources, path)
        })
        .expect("the fixture is readable");
        assert_eq!(
            reads,
            [
                "crates/jlreq-conformance/milestones/M1.ids",
                "crates/jlreq-conformance/milestones/M2.ids",
                "engines/a/milestones/CURRENT",
                "engines/b/milestones/CURRENT",
            ]
        );

        let suite_error = milestone_partition_violations(&tracked, &[], |_| {
            Err(io::Error::other("unreadable suite"))
        })
        .expect_err("suite reading happens before engine iteration");
        assert_eq!(suite_error.to_string(), "unreadable suite");
    }

    /// Replacing a gate with output or another engine must invalidate its declaration.
    #[test]
    fn a_required_engine_must_run_its_own_suite() -> io::Result<()> {
        let root = shared::workspace_root()?;
        let relative = tracked_files(&root)?
            .iter()
            .map(|file| shared::repository_path(file, &root))
            .collect::<io::Result<Vec<_>>>()?;
        let read = |path: &str| fs::read_to_string(root.join(path));
        let (manifests, _) = engines::discover(&relative, read)?;
        let justfile = read("Justfile")?;
        require(!manifests.is_empty(), "no engines to check".to_owned())?;
        for manifest in &manifests {
            let name = &manifest.name;
            let current = format!("engines/{name}/milestones/CURRENT");
            let incomplete = milestone_partition_violations(&relative, &manifests, |path| {
                if path == current {
                    Ok("0".to_owned())
                } else {
                    read(path)
                }
            })?;
            require(
                incomplete.iter().any(|message| message.contains(&current)),
                format!("accepted {current} = 0"),
            )?;
            let gate = format!("    just {name}-milestone ");
            let milestone = format!("    just _engine-milestone {name} ");
            for (before, after) in [
                (gate.as_str(), "    @echo "),
                (gate.as_str(), "    true # "),
                (milestone.as_str(), "    just _engine-milestone other "),
                ("-milestone current", "-milestone 0"),
                ("-- engine-milestone ", "-- inoperative "),
                (
                    "{{ quote(engine) }} {{ quote(m) }}",
                    "{{ quote(m) }} {{ quote(engine) }}",
                ),
            ] {
                let changed = justfile.replace(before, after);
                require(
                    changed != justfile,
                    format!("{before} is missing from the fixture"),
                )?;
                let violations = manifest_violations(&manifests, &changed, read)?;
                require(
                    violations
                        .iter()
                        .any(|message| message.contains(&manifest.gate)),
                    format!("{name}: accepted {before} => {after}"),
                )?;
            }
        }
        Ok(())
    }

    #[test]
    fn the_engine_manifests_hold_over_this_tree() -> io::Result<()> {
        let root = shared::workspace_root()?;
        let relative: Vec<String> = tracked_files(&root)?
            .iter()
            .map(|file| shared::repository_path(file, &root))
            .collect::<io::Result<_>>()?;
        let (manifests, unread) =
            engines::discover(&relative, |path| fs::read_to_string(root.join(path)))?;
        require(unread.is_empty(), format!("{unread:#?}"))?;
        require(manifests.len() >= 2, format!("{manifests:#?}"))?;
        let found = manifest_violations(
            &manifests,
            &fs::read_to_string(root.join("Justfile"))?,
            |path| fs::read_to_string(root.join(path)),
        )?;
        require(found.is_empty(), format!("{found:#?}"))?;
        let milestones = milestone_partition_violations(&relative, &manifests, |path| {
            fs::read_to_string(root.join(path))
        })?;
        require(milestones.is_empty(), format!("{milestones:#?}"))
    }

    #[test]
    fn the_retired_history_path_still_requires_valid_figure_and_recipe_checks() {
        let history = "DEVELOPMENT-HISTORY.md";
        let summary = "| `spacing` | 120 |\n| **Total** | 120 |\n";
        let fixture = crate::write::Scratch::new(
            "census-prose",
            &[
                (super::CENSUS_SUMMARY, summary),
                (history, "census spacing 999\n"),
            ],
        )
        .expect("write the census fixture");
        let root = fixture.path();
        let violations =
            census_figure_violations(root, &[root.join(history)]).expect("read the documents");
        let invalid_figure = violations
            .iter()
            .any(|line| line.starts_with(history) && line.contains("999"));
        assert_eq!((super::runs_recipes(history), invalid_figure), (true, true));
        assert!(!super::runs_recipes("CHANGELOG.md"));
    }
}
