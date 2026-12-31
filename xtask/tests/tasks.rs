// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! That the recipes a person runs are the recipes the pipeline runs, and that what is written in two places says one thing in both.
//!
//! The `Justfile` is where a gate is defined, and `.github/workflows/ci.yml` promises that every job runs the recipe a developer runs, so that the two cannot drift.
//! Nothing held either half of that promise.
//! A job could run a command no recipe runs, which a developer cannot answer before pushing, and an aggregate could name a recipe no job runs, which `just ci` then offers as something CI enforces while nothing does.
//!
//! Every check here reads configuration as text and starts no process, so none of them waits on a build.

mod check_support;

use check_support::{ensure, ensure_eq};

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr as _;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use xtask::workflow::{self, Job, Workflow};

#[derive(Debug)]
enum TestError {
    Io(io::Error),
    Violation(String),
}

impl From<io::Error> for TestError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<String> for TestError {
    fn from(error: String) -> Self {
        Self::Violation(error)
    }
}

impl fmt::Display for TestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Violation(error) => formatter.write_str(error),
        }
    }
}

impl std::error::Error for TestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Violation(_) => None,
        }
    }
}

/// The workflow whose jobs a merge is held to.
const CI: &str = ".github/workflows/ci.yml";

/// The manual workflow that runs every gate and builds the release artifacts.
const RELEASE_CHECK: &str = ".github/workflows/release-check.yml";

/// The line that reuses the sharded mutation workflow.
const CALL_MUTANTS: &str = "uses: ./.github/workflows/mutants.yml";

/// The script that runs the recipes of one matrix row and refuses a changed tree.
///
/// Kani and reader coverage have separate steps.
const RUN_GATES: &str = "for recipe in $RECIPES; do\nif [ \"$recipe\" != kani ] && [ \"$recipe\" != coverage ]; then\nopam exec -- just \"$recipe\"\nfi\ndone\ngit diff --exit-code";

/// The script that proves one part of the Kani harnesses, with less memory than the runner has.
const PROVE_PART: &str = "ulimit -v 14680064\njust kani \"$PART/$PARTS\"\ngit diff --exit-code";

/// The project aggregate whose `needs` list names the checks the required status bridge preserves.
const AGGREGATOR: &str = "ci-required";

/// Expand the merge checks through each group of recipes.
const AGGREGATES: [&str; 3] = ["ci", "check", "design"];

/// The prefix a CI step may put before `just`.
///
/// `ocaml/setup-ocaml` puts `opam` on the search path and deliberately not the switch's own `bin` directory, and `opam exec --` is what adds it for the one command after it.
const WRAPPER: &str = "opam exec -- ";

/// The commands a required job may run that are not a recipe, by how the script begins, each with what it puts in place.
///
/// A job that runs anything but a recipe runs a gate a developer cannot run before pushing, unless all it does is install a tool a recipe after it uses.
/// These are the ones that do only that.
const INSTALLS: [(&str, &str); 2] = [
    (
        "rustup toolchain install ",
        "the pinned Rust compiler with Clippy and rustfmt",
    ),
    (
        "asset=\"actionlint_",
        "the checksum-verified actionlint archive",
    ),
];

/// The directory above this crate's own, which is the repository root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// One file of the repository, named by its path from the root.
fn read(name: &str) -> Result<String, TestError> {
    fs::read_to_string(root().join(name)).map_err(|error| format!("{name}: {error}").into())
}

/// One recipe of the `Justfile`.
#[derive(Debug)]
struct Recipe {
    /// The recipes its header names after the colon, which `just` runs before its body.
    dependencies: Vec<String>,
    /// Every line of its body that is not a comment, trimmed.
    body: Vec<String>,
}

impl Recipe {
    /// The recipes it runs: those it depends on, then those its body starts with `just`.
    fn runs(&self) -> Vec<String> {
        let mut found = self.dependencies.clone();
        found.extend(self.body.iter().flat_map(|line| invoked(line)));
        found
    }
}

/// Every recipe of a `Justfile`, by name.
///
/// A line at the left margin opens a recipe when it has a colon outside quotes that is not the colon of `:=`, and the indented lines after it are its body.
/// Anything else at the margin — an assignment, a setting, an attribute, a comment — closes the recipe before it and opens none.
fn recipes(justfile: &str) -> BTreeMap<String, Recipe> {
    let mut found: BTreeMap<String, Recipe> = BTreeMap::new();
    let mut open: Option<String> = None;
    for line in justfile.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with([' ', '\t']) {
            let command = line.trim();
            if command.starts_with('#') {
                continue;
            }
            if let Some(recipe) = open.as_ref().and_then(|name| found.get_mut(name)) {
                recipe.body.push(command.to_owned());
            }
            continue;
        }
        open = None;
        if line.starts_with(['#', '[']) || line.contains(":=") {
            continue;
        }
        if let Some((name, dependencies)) = header(line) {
            found.insert(
                name.clone(),
                Recipe {
                    dependencies,
                    body: Vec::new(),
                },
            );
            open = Some(name);
        }
    }
    found
}

/// The name and the dependencies of a recipe header, or `None` for a line that is not one.
fn header(line: &str) -> Option<(String, Vec<String>)> {
    let mut quote: Option<char> = None;
    let mut colon = None;
    for (at, character) in line.char_indices() {
        if let Some(open) = quote {
            if open == character {
                quote = None;
            }
        } else if character == '"' || character == '\'' {
            quote = Some(character);
        } else if character == ':' {
            colon = Some(at);
            break;
        }
    }
    let at = colon?;
    let signature = line.get(..at)?;
    let rest = line.get(at..)?.strip_prefix(':')?;
    let name = signature.split_whitespace().next()?.trim_start_matches('@');
    let mut dependencies = Vec::new();
    let mut arguments = false;
    for word in rest.split_whitespace() {
        if arguments {
            arguments = !word.ends_with(')');
            continue;
        }
        if word == "&&" {
            continue;
        }
        if let Some(called) = word.strip_prefix('(') {
            arguments = !called.ends_with(')');
            dependencies.push(called.trim_end_matches(')').to_owned());
            continue;
        }
        dependencies.push(word.to_owned());
    }
    Some((name.to_owned(), dependencies))
}

/// Every recipe `text` runs as `just <recipe>`, in the order it names them.
///
/// `just` counts only as a word of its own followed by a recipe's name, so neither `adjust ` nor `just@1.50.0` is a run, and neither is `just --list`.
fn invoked(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices("just ") {
        let before = text.get(..at).and_then(|head| head.chars().next_back());
        if before.is_some_and(|character| {
            character.is_ascii_alphanumeric() || "_-./@".contains(character)
        }) {
            continue;
        }
        let after = text
            .get(at..)
            .and_then(|tail| tail.strip_prefix("just "))
            .unwrap_or_default();
        let name: String = after
            .chars()
            .take_while(|character| {
                character.is_ascii_alphanumeric() || *character == '-' || *character == '_'
            })
            .collect();
        if !name.is_empty() && !name.starts_with('-') {
            found.push(name);
        }
    }
    found
}

/// Every recipe `roots` reach, themselves included, through dependencies and through `just` in a body.
fn reachable(
    recipes: &BTreeMap<String, Recipe>,
    roots: impl IntoIterator<Item = String>,
) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut pending: Vec<String> = roots.into_iter().collect();
    while let Some(name) = pending.pop() {
        if let Some(recipe) = recipes.get(&name)
            && !seen.contains(&name)
        {
            pending.extend(recipe.runs());
        }
        seen.insert(name);
    }
    seen
}

/// Every workflow, as its file name and its text, in name order.
fn workflows() -> Result<Vec<(String, String)>, TestError> {
    Ok(workflow::sources(&root())?)
}

/// The jobs `ci-required` waits for, which are the jobs a merge is held to.
fn required(jobs: &[Job<'_>]) -> Result<BTreeSet<String>, TestError> {
    let aggregator = jobs
        .iter()
        .find(|job| job.name() == AGGREGATOR)
        .ok_or_else(|| format!("{CI} has no `{AGGREGATOR}` job"))?;
    let needs: BTreeSet<String> = aggregator
        .needs()
        .iter()
        .copied()
        .map(str::to_owned)
        .collect();
    if needs.is_empty() {
        return Err(format!("`{AGGREGATOR}` names no job it waits for").into());
    }
    Ok(needs)
}

/// Whether `script` runs at least one recipe and does nothing else.
fn runs_only_recipes(script: &str) -> bool {
    let commands: Vec<&str> = script
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    !commands.is_empty()
        && commands.iter().all(|line| {
            line.strip_prefix(WRAPPER)
                .unwrap_or(line)
                .starts_with("just ")
        })
}

const READER_MODULES: [&str; 3] = ["lean", "haskell_proof", "reference_tab_proof"];

#[test]
fn coverage_measures_the_reader_proofs_together_with_the_regular_tests() {
    let recipes = recipes(&read("Justfile").expect("read the Justfile"));
    let coverage = recipes.get("coverage").expect("missing coverage");
    let filters = READER_MODULES
        .map(|name| format!("{name}::tests::"))
        .join(" ");
    let steps = [
        "cargo llvm-cov clean --workspace",
        "cargo llvm-cov --locked -p xtask --no-report",
        &format!(
            "cargo llvm-cov --locked -p xtask --lib --no-report -- --ignored --test-threads=1 --nocapture {filters}"
        ),
        "cargo llvm-cov report -p xtask --ignore-filename-regex '(/tests/)' --fail-under-lines 82 --fail-under-regions 83 --summary-only",
    ];
    assert_eq!(
        coverage.dependencies,
        ["_nextest-leak-fixture", "_coverage-base"]
    );
    let base = recipes
        .get("_coverage-base")
        .expect("missing shared coverage setup");
    let combined = recipes
        .get("_coverage-combined")
        .expect("missing combined coverage");
    let readers = recipes
        .get("_coverage-readers")
        .expect("missing reader selection");
    let report = recipes
        .get("_coverage-report")
        .expect("missing coverage report");
    let [clean, regular, local, thresholds] = steps;
    assert!(
        base.body
            .windows(2)
            .next_back()
            .is_some_and(|pair| pair == [clean, regular]),
        "begin with a fresh xtask profile from the regular tests"
    );
    assert_eq!(combined.dependencies, coverage.dependencies);
    assert_eq!(
        coverage.body,
        [local, "just _coverage-report"],
        "measure all local readers"
    );
    assert_eq!(
        combined.body,
        [
            "cargo run --quiet --locked -p xtask -- reader-coverage merge {{ quote(total) }}",
            "just _coverage-report"
        ],
        "validate all profiles before reporting"
    );
    assert_eq!(
        readers.body,
        [
            clean,
            "cargo run --quiet --locked -p xtask -- reader-coverage run {{ quote(part) }} {{ quote(total) }}"
        ],
        "measure one nonempty part"
    );
    assert_eq!(
        report.body,
        [thresholds],
        "use both xtask coverage thresholds"
    );
}

#[test]
fn only_coverage_runs_the_reader_proofs() {
    let justfile = read("Justfile").expect("the Justfile is readable");
    let repeated: Vec<String> = recipes(&justfile)
        .into_iter()
        .filter(|(name, recipe)| {
            name != "coverage"
                && READER_MODULES
                    .map(|module| format!("{module}::tests::"))
                    .iter()
                    .any(|proofs| recipe.body.iter().any(|line| line.contains(proofs)))
        })
        .map(|(name, _)| name)
        .collect();
    assert_eq!(repeated, Vec::<String>::new());
}

/// The recipes that the release workflow runs, read from the rows of its matrix.
fn hosted_gates(workflow: &str) -> BTreeSet<String> {
    workflow
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "recipes: >-")
        .take_while(|line| *line != "]') }}")
        .filter_map(|line| line.strip_prefix('"'))
        .map(|row| row.trim_end_matches(['"', ',']))
        .flat_map(str::split_whitespace)
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_release_workflow_runs_every_local_gate() {
    let recipes = recipes(&read("Justfile").expect("the Justfile is readable"));
    let local = recipes.get("local-check").expect("local-check exists");
    let source = read(RELEASE_CHECK).expect("the release workflow is readable");
    let workflow = Workflow::parse(&source);

    let mut hosted = hosted_gates(&source);
    if source.lines().any(|line| line.trim() == CALL_MUTANTS) {
        hosted.insert("mutants".to_owned());
    }
    if workflow.jobs().iter().any(|job| job.name() == "kani") {
        hosted.insert("kani".to_owned());
    }
    let required: BTreeSet<String> = local.dependencies.iter().cloned().collect();
    assert_eq!(hosted, required, "each local gate needs a hosted job");
    assert!(source.contains("census-all conform-documents"));

    let gates = workflow
        .jobs()
        .iter()
        .find(|job| job.name() == "gates")
        .expect("the gates have a job");
    let run = gates
        .steps()
        .iter()
        .find(|step| step.value("run").is_some_and(|run| run == RUN_GATES))
        .expect("the job runs the recipes of its row");
    let condition = gates.condition();
    assert_eq!(condition.as_deref(), Some("inputs.recipes != 'kani'"));
    assert_eq!(run.value("if"), None);
    assert_eq!(run.value("continue-on-error"), None);

    let release = recipes.get("release-check").expect("release-check exists");
    let steps = ["_clean-tree", "local-check", "release-candidate"];
    assert_eq!(release.runs(), steps);
}

#[test]
fn the_reader_matrix_adds_the_remaining_parts_only_for_coverage() {
    let source = read(RELEASE_CHECK).expect("release workflow");
    let source = source.lines().map(str::trim).collect::<Vec<_>>().join("\n");
    assert_eq!(
        source.matches("reader: [1]").count(),
        1,
        "one reader matrix"
    );
    let (matrix, rest) = source
        .split_once("reader: [1]\n")
        .expect("start at the first reader part");
    assert!(matrix.contains("\"coverage\","));
    let (condition, rows) = rest.split_once("&& '[\n").expect("extra reader jobs");
    let expected = "include: >-\n${{ fromJSON((inputs.recipes == '' || contains(format(' {0} ', inputs.recipes), ' coverage '))";
    assert_eq!(condition.trim(), expected);
    let (parts, _) = rows
        .split_once("]' || '[]') }}")
        .expect("no readers for unrelated input");
    let names = (2..=12)
        .map(|part| format!(r#"{{"recipes":"coverage","reader":{part}}}"#))
        .collect::<Vec<_>>();
    assert_eq!(parts.trim(), names.join(",\n"));
}

#[test]
fn the_hosted_report_requires_every_reader_profile() {
    let source = read(RELEASE_CHECK).expect("read the release workflow");
    let workflow = Workflow::parse(&source);
    let job = |name: &str| {
        workflow
            .jobs()
            .iter()
            .find(|job| job.name() == name)
            .expect("coverage job")
    };
    let reader = "contains(format(' {0} ', matrix.recipes), ' coverage ')";
    let steps = job("gates").steps();
    let run = steps
        .iter()
        .find(|step| {
            step.value("run").as_deref()
                == Some("opam exec -- just _coverage-readers \"$PART\" 12\ngit diff --exit-code")
        })
        .expect("run each reader part");
    assert_eq!(run.value("if").as_deref(), Some(reader));
    assert_eq!(run.value("PART").as_deref(), Some("${{ matrix.reader }}"));
    assert_eq!(run.value("continue-on-error"), None);
    let upload = job("gates")
        .using("actions/upload-artifact@")
        .find(|step| step.value("if").as_deref() == Some(reader))
        .expect("save the profile");
    assert_eq!(
        upload.value("name").as_deref(),
        Some("reader-profile-${{ matrix.reader }}")
    );
    assert_eq!(
        upload.value("path").as_deref(),
        Some("target/llvm-cov-target/readers-*.profraw")
    );
    assert_eq!(upload.value("if-no-files-found").as_deref(), Some("error"));
    let report = job("coverage");
    let mut before_download = report.steps().iter().take_while(|step| {
        step.value("uses")
            .is_none_or(|action| !action.starts_with("actions/download-artifact@"))
    });
    assert!(
        before_download.any(|step| step.value("run").as_deref()
            == Some("mkdir -p target && mkdir target/reader-parts"))
    );
    let download = job("coverage")
        .using("actions/download-artifact@")
        .next()
        .expect("collect profiles");
    assert_eq!(
        download.value("pattern").as_deref(),
        Some("reader-profile-*")
    );
    assert_eq!(
        download.value("path").as_deref(),
        Some("target/reader-parts")
    );
    assert_eq!(download.value("merge-multiple").as_deref(), Some("true"));
    let combined = job("coverage")
        .steps()
        .iter()
        .find(|step| {
            step.value("run").as_deref() == Some("just _coverage-combined 12\ngit diff --exit-code")
        })
        .expect("one combined report");
    for step in [upload, download, combined] {
        assert_eq!(step.value("continue-on-error"), None);
    }
    for step in [download, combined] {
        assert_eq!(step.value("if"), None);
    }
}

#[test]
fn the_release_workflow_proves_every_part_of_the_kani_harnesses() {
    let source = read(RELEASE_CHECK).expect("the release workflow is readable");
    let workflow = Workflow::parse(&source);
    let keys = ["PART", "PARTS", "if", "continue-on-error"];
    let proofs: Vec<_> = workflow
        .jobs()
        .iter()
        .filter(|job| job.name() == "kani")
        .flat_map(Job::steps)
        .filter(|step| step.value("run").is_some_and(|run| run == PROVE_PART))
        .map(|step| keys.map(|key| step.value(key).unwrap_or_default()))
        .collect();
    let values = ["${{ matrix.part }}", "${{ strategy.job-total }}", "", ""];
    assert_eq!(proofs, [values]);

    let parts = source
        .lines()
        .find_map(|line| line.trim().strip_prefix("part: [")?.strip_suffix(']'))
        .expect("the job has a matrix of parts");
    let counted: Vec<_> = (1_usize..)
        .zip(parts.split(", "))
        .map(|(part, _)| part.to_string())
        .collect();
    assert_eq!(parts, counted.join(", "), "the parts count from one");
}

#[test]
fn the_full_local_check_keeps_every_gate() -> Result<(), TestError> {
    let recipes = recipes(&read("Justfile")?);
    let full = recipes
        .get("local-check")
        .ok_or_else(|| "missing local-check".to_owned())?;
    let required = "ci feature-matrix verify doc examples package no-std wasm wasm-run \
                    fuzz-clippy fuzz-check coverage kani smt smt-selftest miri-check \
                    lean-gate lean-selftest-gate haskell-proof reference-tab-proof \
                    semver msrv ocaml-gate racket-gate census-all conform-documents \
                    conform-exhaustive mutants";
    let peers = ["census-all", "conform-documents"];
    ensure!(
        full.dependencies
            .windows(peers.len())
            .any(|steps| steps == peers),
        "compare documents immediately after the census builds the peers"
    );
    for name in required.split_whitespace() {
        ensure!(
            full.dependencies
                .iter()
                .any(|dependency| dependency == name),
            "local-check must require {name}"
        );
        let gate = recipes.get(name).ok_or_else(|| format!("missing {name}"))?;
        ensure!(
            !skips_without_a_command(gate),
            "{name} must fail without its toolchain"
        );
    }
    Ok(())
}

#[test]
fn every_recipe_a_workflow_runs_is_one_the_justfile_declares() -> Result<(), TestError> {
    let recipes = recipes(&read("Justfile")?);
    let mut asked = BTreeSet::new();
    let mut unknown = Vec::new();
    for (file, source) in workflows()? {
        let workflow = Workflow::parse(&source);
        for job in workflow.jobs() {
            for name in job.scripts().flat_map(|script| invoked(&script)) {
                asked.insert(name.clone());
                if !recipes.contains_key(&name) {
                    unknown.push(format!("{file}: {}: just {name}", job.name()));
                }
            }
        }
    }
    for recipe in [
        "ci",
        "release-candidate",
        "_fuzz-target",
        "_mutants",
        "mutants-merge",
    ] {
        ensure!(asked.contains(recipe), "no workflow runs just {recipe}");
    }
    ensure!(
        unknown.is_empty(),
        "a workflow runs a recipe the Justfile does not declare, so the job fails for a reason that is not the gate it names: {unknown:#?}"
    );
    Ok(())
}

/// A floating nightly brings new lints and flags without a change to this tree.
#[test]
fn every_nightly_command_runs_the_dated_toolchain() {
    let justfile = read("Justfile").expect("the Justfile is readable");
    let loose: Vec<&str> = justfile
        .lines()
        .filter(|line| {
            line.split("cargo +")
                .skip(1)
                .any(|command| !command.starts_with("{{ nightly }} "))
        })
        .collect();
    assert_eq!(loose, Vec::<&str>::new());
    let pin = format!("nightly := \"{}\"", xtask::MIRI_TOOLCHAIN);
    assert_eq!(justfile.lines().filter(|line| *line == pin).count(), 1);
}

#[test]
fn every_required_job_runs_a_recipe_and_nothing_but_an_installer_besides() -> Result<(), TestError>
{
    let source = read(CI)?;
    let workflow = Workflow::parse(&source);
    let jobs = workflow.jobs();
    let required = required(jobs)?;
    let mut idle = Vec::new();
    let mut unanswerable = Vec::new();
    let mut installed = BTreeSet::new();
    for job in jobs.iter().filter(|job| required.contains(job.name())) {
        let mut ran = false;
        for script in job.scripts() {
            if runs_only_recipes(&script) {
                ran = true;
                continue;
            }
            match INSTALLS.iter().find(|(start, _)| script.starts_with(start)) {
                Some((start, _)) => {
                    installed.insert(*start);
                },
                None => unanswerable.push(format!("{}: {script}", job.name())),
            }
        }
        if !ran {
            idle.push(job.name().to_owned());
        }
    }
    ensure!(
        idle.is_empty(),
        "a required job runs no recipe, so what it gates is defined in the workflow alone and a developer has no command that answers it before pushing: {idle:?}"
    );
    ensure!(
        unanswerable.is_empty(),
        "a required job runs a command that is neither a recipe nor one of the installers `INSTALLS` names; put the command in a recipe and run the recipe: {unanswerable:#?}"
    );
    let stale: Vec<&str> = INSTALLS
        .iter()
        .map(|(start, _)| *start)
        .filter(|start| !installed.contains(start))
        .collect();
    ensure!(
        stale.is_empty(),
        "`INSTALLS` excuses a command no required job runs any more: {stale:?}"
    );
    Ok(())
}

#[test]
fn every_recipe_an_aggregate_names_is_one_a_required_job_runs() -> Result<(), TestError> {
    let recipes = recipes(&read("Justfile")?);
    let source = read(CI)?;
    let workflow = Workflow::parse(&source);
    let jobs = workflow.jobs();
    let required = required(jobs)?;
    let ran = reachable(
        &recipes,
        jobs.iter()
            .filter(|job| required.contains(job.name()))
            .flat_map(Job::scripts)
            .flat_map(|script| invoked(&script)),
    );
    let mut named = BTreeSet::new();
    for aggregate in AGGREGATES {
        let recipe = recipes
            .get(aggregate)
            .ok_or_else(|| format!("the Justfile has no `{aggregate}` recipe"))?;
        named.extend(
            recipe
                .runs()
                .into_iter()
                .filter(|name| !AGGREGATES.contains(&name.as_str())),
        );
    }
    ensure!(
        named.len() > 20 && ran.len() > 20,
        "the aggregates name {} recipe(s) and the required jobs run {}, which is not the Justfile and the pipeline this reads",
        named.len(),
        ran.len()
    );
    ensure!(
        named.is_subset(&ran),
        "CI does not run {:?}",
        named.difference(&ran).collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn the_test_sequence_refuses_an_unknown_name_or_extra_arguments() {
    let gate = xtask::gate("test-series");
    assert_eq!(gate.map(|found| found.name), Some("test-series"));
    let run = gate.expect("the test sequence has a gate").run;
    for arguments in [
        vec![],
        vec!["suite".to_owned()],
        vec!["test".to_owned(), "--help".to_owned()],
    ] {
        let failure = run(&arguments).expect_err("only a single registered sequence can run");
        assert_eq!(failure.kind(), io::ErrorKind::InvalidInput);
    }
}

fn commands(recipe: &Recipe) -> io::Result<Vec<String>> {
    let mut result = Vec::new();
    for line in &recipe.body {
        if let Some((prefix, name)) = line.split_once("cargo run --quiet -p xtask -- test-series ")
        {
            for args in xtask::test_commands(name)? {
                result.push(format!("{prefix}cargo {args}"));
            }
        } else {
            result.push(line.clone());
        }
    }
    Ok(result)
}

#[test]
fn local_and_ci_tests_share_the_checks_after_the_workspace_run() {
    let manifest = read("crates/jlreq-conformance/Cargo.toml").expect("runner manifest");
    assert!(manifest.split("[[test]]").skip(1).any(|test| {
        let fields: BTreeSet<_> = test
            .lines()
            .map(str::trim)
            .take_while(|line| !line.starts_with('['))
            .collect();
        fields.contains("name = \"transport\"")
            && fields.contains("path = \"tests/transport.rs\"")
            && fields.contains("harness = false")
    }));
    let source = read("Justfile").expect("Justfile");
    let list = recipes(&source);
    for (name, first) in [
        ("test", "cargo nextest run --workspace --all-features"),
        (
            "test-ci",
            "cargo nextest run --profile ci --workspace --all-features",
        ),
    ] {
        let recipe = list.get(name).expect("workspace tests");
        assert_eq!(
            recipe.body,
            [format!("cargo run --quiet -p xtask -- test-series {name}")]
        );
        let steps = commands(recipe).expect("registered sequence");
        assert_eq!(
            steps,
            [
                first,
                "cargo nextest run --no-tests=fail -p jlreq-core --lib -- --ignored --exact pipeline::tests::ten_thousand_cluster_standard_paragraph_stays_below_the_search_budget",
                "cargo nextest run --no-tests=fail --release -p jlreq-core --lib -- --ignored --exact pipeline::tests::zero_width_pathological_paragraph_stops_at_the_default_search_budget",
                "cargo test -p jlreq-conformance --test transport --all-features",
                "cargo test --workspace --doc --all-features",
            ]
        );
    }
}

#[test]
fn each_layout_sequence_keeps_the_selected_cargo_targets() {
    let source = read("Justfile").expect("Justfile");
    let all = recipes(&source);
    for name in [
        "conform-styles",
        "conform-tables",
        "conform-ruby",
        "conform-sentences",
        "conform-tabs",
        "conform-orientation",
        "conform-sublines",
        "conform-alignment",
        "conform-jidori",
        "conform-marks",
        "conform-expansion",
    ] {
        let recipe = all.get(name).expect("layout recipe");
        assert_eq!(
            recipe.body,
            [format!("cargo run --quiet -p xtask -- test-series {name}")]
        );
        let expected = REQUIRED_COMMANDS
            .iter()
            .filter_map(|(group, command)| (*group == name).then_some(*command))
            .collect::<BTreeSet<_>>();
        let steps = commands(recipe).expect("named tests");
        assert_eq!(steps.len(), expected.len());
        assert_eq!(
            steps.iter().map(String::as_str).collect::<BTreeSet<_>>(),
            expected
        );
    }
}

#[test]
fn proof_checks_keep_the_exact_ignored_tests_and_the_windows_skip() {
    let source = read("Justfile").expect("Justfile");
    let list = recipes(&source);
    let smt = list.get("smt-selftest").expect("SMT tests");
    let kani = list.get("kani-runner").expect("Kani tests");
    assert!(!source.contains("--exact"));
    assert_eq!(
        commands(smt).expect("SMT sequence"),
        [
            "cargo nextest run --locked -p xtask --lib --no-tests=fail --ignore-default-filter -- --ignored --exact smt::tests::the_solver_proves_production_and_rejects_a_changed_multiplication"
        ]
    );
    assert_eq!(
        kani.body,
        [
            r#"{{ if os() == "windows" { "Write-Output 'SKIPPED kani-runner: Kani does not run on Windows'" } else { "cargo run --quiet -p xtask -- test-series kani-runner" } }}"#
        ]
    );
    assert_eq!(
        xtask::test_commands("kani-runner").expect("Kani sequence"),
        [
            "test -p xtask --lib kani::tests::conformance_proofs_run_through_the_required_gate -- --ignored --exact --nocapture"
        ]
    );
}

const REQUIRED_COMMANDS: &[(&str, &str)] = &[
    (
        "conform-ruby",
        "cargo nextest run --no-tests=fail -p jlreq-core --test group_ruby -- --exact no_interior_break_can_split_a_group",
    ),
    (
        "test-ci",
        "cargo nextest run --profile ci --workspace --all-features",
    ),
    ("deny", "cargo run --quiet -p xtask -- deny"),
    ("conform", "cargo run --quiet -p xtask -- conform --check"),
    (
        "conform-expansion",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test expansion_stages -- --ignored --exact all_expansion_stages",
    ),
    (
        "conform-marks",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test annotation_geometry -- --ignored --exact all_annotation_cells",
    ),
    (
        "conform-jidori",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test jidori_spacing -- --ignored --exact all_jidori_runs",
    ),
    (
        "conform-styles",
        "cargo nextest run --release --locked --no-tests=fail -p jlreq-core --lib -- --ignored --exact style::tests::product::every_style_has_the_required_outcome",
    ),
    (
        "conform-tables",
        "cargo nextest run --locked --no-tests=fail -p jlreq-core --lib -- --ignored --exact spec::tests::tables::every_lookup_matches_both_transcriptions",
    ),
    (
        "conform-documents",
        "JLREQ_DOCUMENT_PEERS=\"{{ document_peers }}\" cargo nextest run --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact wire_measurements_match_all_six_pairs",
    ),
    (
        "conform-documents",
        "JLREQ_DOCUMENT_PEERS=\"{{ document_peers }}\" cargo nextest run --release --test-threads=1 --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol wire_document_",
    ),
    (
        "conform-documents",
        "JLREQ_DOCUMENT_PEERS=\"{{ document_peers }}\" cargo nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact wire_document_refuses_a_fitting_paragraph_after_eight_million_inspections",
    ),
    (
        "conform-documents",
        "JLREQ_DOCUMENT_PEERS=\"{{ document_peers }}\" cargo nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_sample",
    ),
    (
        "conform-documents",
        "JLREQ_DOCUMENT_PEERS=\"{{ document_peers }}\" cargo nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_haskell",
    ),
    (
        "conform-documents",
        "JLREQ_DOCUMENT_PEERS=\"{{ document_peers }}\" cargo nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_ocaml_through_the_widow_budget",
    ),
    (
        "conform-documents",
        "JLREQ_DOCUMENT_PEERS=\"{{ document_peers }}\" cargo nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_ocaml_recovery_after_refusal",
    ),
    (
        "conform-documents",
        "JLREQ_DOCUMENT_PEERS=\"{{ document_peers }}\" cargo nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_ocaml_search_limits",
    ),
    (
        "conform-documents",
        "JLREQ_DOCUMENT_PEERS=\"{{ document_peers }}\" cargo nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_racket",
    ),
    (
        "conform-documents",
        "cargo nextest run --release --locked --no-tests=fail -p jlreq-conformance --test behavior_lock -- --ignored --exact document_limits_match_the_recorded_engine_responses",
    ),
    (
        "conform",
        "cargo nextest run --locked --no-tests=fail -p jlreq-conformance --bin jlreq-conformance -- --exact tests::suite_limits_never_turn_a_prefix_into_a_complete_run",
    ),
    (
        "conform-ruby",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test group_ruby -- --ignored --exact all_group_positions",
    ),
    (
        "conform-alignment",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test paragraph_alignment -- --ignored --exact all_indented_lines",
    ),
    (
        "conform-ruby",
        "cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::checked_ruby_routes_agree_and_propagate_errors",
    ),
    (
        "conform-ruby",
        "cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::ruby::source_tests::serial_readings_require_a_nonempty_base_inside_the_line",
    ),
    (
        "conform-ruby",
        "cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::ruby::source_tests::both_roles_keep_the_slots_of_each_source_in_both_modes",
    ),
    (
        "conform-ruby",
        "cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::phonetic_overrides_cannot_hide_a_base_outside_the_line",
    ),
    (
        "conform-ruby",
        "cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::suppressed_spaces_keep_the_reading_clearance_for_each_ruby_kind",
    ),
    (
        "conform-ruby",
        "cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::joint_duplicate_ruby_shares_clearance_without_losing_attachments",
    ),
    (
        "conform",
        "cargo nextest run --locked --no-tests=fail -p jlreq-conformance --bin jlreq-conformance -- --exact tests::each_suite_field_rejects_a_wrong_json_type",
    ),
    (
        "conform",
        "cargo nextest run --locked --no-tests=fail -p jlreq-conformance --bin jlreq-sample-engine -- --exact tests::invalid_paragraph_values_return_the_first_protocol_error",
    ),
    (
        "conform-sublines",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test parallel_sublines -- --ignored --exact all_sublines",
    ),
    (
        "conform-ruby",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test ruby_runs -- --ignored --exact all_ruby_runs",
    ),
    (
        "conform-orientation",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test western_orientation -- --ignored --exact all_western_runs",
    ),
    (
        "conform-tabs",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test tab_fields -- --ignored --exact all_tab_fields",
    ),
    (
        "conform-sentences",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test sentence_spacing -- --ignored --exact all_sentence_boundaries",
    ),
    (
        "conform-tables",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test numeric_unit_breaks -- --ignored --exact all_digit_unit_pairs",
    ),
    (
        "conform-tables",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test word_space_adjustment -- --ignored --exact all_two_space_lines",
    ),
    (
        "conform-tables",
        "cargo nextest run --release --no-tests=fail -p jlreq-core --test line_end_reduction -- --ignored --exact all_final_dot_pairs",
    ),
    (
        "conform-exhaustive",
        "cargo run --quiet -p xtask -- conform --exhaustive {{ quote(rule) }}",
    ),
    (
        "conform",
        "cargo run --quiet -p jlreq-conformance -- run --verbose {{ sample_engine }} crates/jlreq-conformance/suite.ndjson",
    ),
    (
        "haskell-test",
        "target/haskell/jlreq-haskell-tests {{ haskell_engine }}",
    ),
    ("ocaml-test", "dune runtest engines/ocaml"),
    ("test-engine-racket", "raco test engines/racket/tests"),
    (
        "_engine-milestone",
        "cargo run --quiet -p xtask -- engine-milestone {{ quote(engine) }} {{ quote(m) }}",
    ),
    (
        "lean-selftest-gate",
        "cargo run --quiet -p xtask -- lean-selftest",
    ),
    (
        "census-engine",
        "cargo run --quiet -p xtask -- census-engine {{ quote(engine) }} {{ quote(kind) }} {{ quote(census_probe) }}",
    ),
    (
        "_build-census",
        "cargo run --quiet -p xtask -- engines --census-args {{ census_dir }}/engines.txt",
    ),
    (
        "_build-census",
        r#"while read -r recipe _; do just "$recipe" < /dev/null || exit 1; done < {{ census_dir }}/engines.txt"#,
    ),
    (
        "census-all",
        "cargo run --quiet -p xtask -- census-all {{ census_probe }} {{ census_summary }} --build",
    ),
    (
        "haskell-proof",
        "cargo run --quiet -p xtask -- haskell-proof",
    ),
    (
        "reference-tab-proof",
        "cargo run --quiet -p xtask -- reference-tab-proof",
    ),
];

fn runs_in_normal_ci(item: &syn::Item) -> bool {
    let syn::Item::Fn(function) = item else {
        return false;
    };
    let has = |name: &str| function.attrs.iter().any(|attr| attr.path().is_ident(name));
    has("test") && !has("ignore") && !has("cfg") && !has("cfg_attr")
}

#[test]
fn each_exhaustive_layout_target_has_a_case_in_normal_ci() -> Result<(), TestError> {
    let mut absent = Vec::new();
    for &(_, command) in REQUIRED_COMMANDS {
        let Some((_, arguments)) = command.split_once("-p jlreq-core --test ") else {
            continue;
        };
        let Some((target, _)) = arguments.split_once(" -- --ignored --exact ") else {
            continue;
        };
        let source = read(&format!("crates/jlreq-core/tests/{target}.rs"))?;
        let file = xtask::syntax::parse_file(&source).map_err(io::Error::other)?;
        if !file.items.iter().any(runs_in_normal_ci) {
            absent.push(target);
        }
    }
    ensure!(absent.is_empty(), "no active layout cases in {absent:?}");
    Ok(())
}

#[test]
fn the_leak_fixture_build_finishes_before_the_readiness_deadline_starts() -> Result<(), TestError> {
    let compile = "cargo test --locked -p xtask --test nextest_leaks --no-run";
    let recipes = recipes(&read("Justfile")?);
    let builds_fixture = |dependency: &String| {
        recipes
            .get(dependency)
            .is_some_and(|build| build.body == [compile])
    };
    for name in ["test", "test-ci", "coverage"] {
        let recipe = recipes.get(name).ok_or_else(|| format!("missing {name}"))?;
        ensure!(
            recipe.dependencies.iter().any(builds_fixture),
            "{name} must build the isolated xtask test before timing the Nextest fixture"
        );
    }
    Ok(())
}

#[test]
fn ocaml_checks_paragraphs_documents_and_refusals_with_the_case_probe() {
    let justfile = read("Justfile").expect("the Justfile is readable");
    let recipes = recipes(&justfile);
    let ocaml = recipes.get("ocaml-test").expect("OCaml checks");
    let probes = ocaml
        .body
        .iter()
        .filter_map(|command| command.strip_prefix("{{ diffcase_probe }} "))
        .filter_map(|command| {
            command.strip_suffix(
                " --engine {{ ocaml_engine }} --suite crates/jlreq-conformance/suite.ndjson",
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        probes,
        [
            "quick-start/two-lines",
            "2.2.4/page-grid-with-one-paragraph",
            "2.5.2/deep-body-before-table",
        ]
    );
}

#[test]
fn the_document_sequence_limits_comparisons_to_the_requested_peers() {
    let justfile = read("Justfile").expect("the Justfile is readable");
    let recipes = recipes(&justfile);
    let documents = recipes.get("conform-documents").expect("document checks");
    assert_eq!(
        documents.body,
        [
            r#"JLREQ_DOCUMENT_PEERS="{{ document_peers }}" cargo run --quiet -p xtask -- test-series document-peers"#,
            "cargo run --quiet -p xtask -- test-series document-lock",
        ]
    );
    let expected = REQUIRED_COMMANDS
        .iter()
        .filter_map(|(group, command)| (*group == "conform-documents").then_some(*command))
        .collect::<Vec<_>>();
    assert_eq!(commands(documents).expect("document commands"), expected);
    assert_eq!(
        commands(documents)
            .expect("document commands")
            .iter()
            .filter(|line| line.contains("--exact document_limits_match_"))
            .count(),
        7
    );
}

#[test]
fn single_comparisons_use_the_declared_sample_and_probe() {
    let source = read("Justfile").expect("Justfile");
    let recipes = recipes(&source);
    let single = recipes.get("census-engine").expect("single comparison");
    assert_eq!(single.dependencies, ["ocaml-build", "_sample-engine"]);
    assert_eq!(
        single.body,
        [
            "cargo run --quiet -p xtask -- census-engine {{ quote(engine) }} {{ quote(kind) }} {{ quote(census_probe) }}"
        ]
    );
    let sample = recipes.get("_sample-engine").expect("Rust engine");
    assert_eq!(
        sample.body,
        ["cargo build --quiet -p jlreq-conformance --bins --target-dir target"]
    );
    for name in ["diffcase", "conform"] {
        let recipe = recipes.get(name).expect("probe recipe");
        assert!(
            recipe
                .dependencies
                .iter()
                .any(|step| step == "_sample-engine")
        );
    }
}

#[test]
fn build_every_selected_engine_before_comparing_answers() {
    let source = read("Justfile").expect("Justfile");
    let recipes = recipes(&source);
    let census = recipes.get("census-all").expect("full census");
    let build = recipes.get("_build-census").expect("census preparation");
    let commands = |recipe: &str| {
        REQUIRED_COMMANDS
            .iter()
            .filter(|(name, _)| *name == recipe)
            .map(|(_, command)| (*command).to_owned())
            .collect::<Vec<_>>()
    };
    let steps = commands("_build-census");
    assert_eq!(steps.len(), 2);
    assert!(build.body.ends_with(&steps));
    assert!(build.dependencies.iter().any(|name| name == "ocaml-build"));
    assert_eq!(census.dependencies, ["_target-dir"]);
    assert_eq!(commands("census-all").len(), 1);
    assert_eq!(census.body, commands("census-all"));
}

#[test]
fn required_checks_reach_the_test_and_comparison_commands() -> Result<(), TestError> {
    let justfile = read("Justfile")?;
    ensure!(
        justfile.lines().any(|line| line == r#"document_peers := "$PWD/" + haskell_engine + ":$PWD/" + ocaml_engine + ":$PWD/" + racket_engine"#),
        "the document checks must compare all three reference engines"
    );
    let recipes = recipes(&justfile);
    for &(name, command) in REQUIRED_COMMANDS {
        let recipe = recipes.get(name).ok_or_else(|| format!("missing {name}"))?;
        ensure!(
            commands(recipe)?
                .iter()
                .filter(|line| *line == command)
                .count()
                == 1
                && !recipe.body.iter().any(|line| line == "exit 0"),
            "{name} must run {command} once without an early success"
        );
    }
    Ok(())
}

#[test]
fn normal_ci_requires_only_the_four_merge_checks() -> Result<(), TestError> {
    let recipes = recipes(&read("Justfile")?);
    let ci = recipes.get("ci").ok_or_else(|| "missing ci".to_owned())?;
    ensure_eq!(
        ci.runs(),
        ["check", "test-ci", "deny", "haskell-gate"],
        "the normal CI budget changed"
    );
    for (engine, stage) in [
        ("haskell", "ci"),
        ("ocaml", "local-check"),
        ("racket", "local-check"),
    ] {
        let manifest = read(&format!("engines/{engine}/engine.toml"))?;
        let expected = format!("verification_stage = \"{stage}\"");
        ensure!(
            manifest.lines().any(|line| line == expected),
            "{engine} must declare its verification stage as {stage}"
        );
    }
    Ok(())
}

/// The optional shortcuts can succeed even when a toolchain is missing.
fn skips_without_a_command(recipe: &Recipe) -> bool {
    recipe.body.iter().any(|line| {
        line.contains("just _conform-engines") || line.contains("xtask -- available-engines")
    }) || (recipe.body.iter().any(|line| line.contains("command -v"))
        && recipe.body.iter().any(|line| line.contains("SKIPPED")))
}

#[test]
fn only_the_optional_engine_recipe_accepts_a_missing_toolchain() {
    let source = read("Justfile").expect("Justfile");
    let list = recipes(&source);
    let optional = list.get("_conform-engines").expect("optional check");
    assert_eq!(
        optional.body,
        ["cargo run --quiet -p xtask -- available-engines"]
    );
    for name in ["_conform-engines", "conform-engines"] {
        assert!(skips_without_a_command(list.get(name).expect("shortcut")));
    }
    for name in ["haskell-gate", "ocaml-gate", "racket-gate"] {
        assert!(!skips_without_a_command(
            list.get(name).expect("required gate")
        ));
    }
}

#[test]
fn no_required_job_runs_a_recipe_that_passes_without_its_toolchain() -> Result<(), TestError> {
    let recipes = recipes(&read("Justfile")?);
    let skipping: BTreeSet<&String> = recipes
        .iter()
        .filter(|(_, recipe)| skips_without_a_command(recipe))
        .map(|(name, _)| name)
        .collect();
    let known = ["_conform-engines", "_lean", "_lean-selftest"];
    if !known
        .iter()
        .all(|name| skipping.iter().any(|found| found == name))
    {
        return Err(format!(
            "the recipes that skip without their toolchain are {skipping:?}, which is not the Justfile this reads"
        )
        .into());
    }
    let source = read(CI)?;
    let workflow = Workflow::parse(&source);
    let jobs = workflow.jobs();
    let required = required(jobs)?;
    let mut hollow = Vec::new();
    for job in jobs.iter().filter(|job| required.contains(job.name())) {
        let ran = reachable(&recipes, job.scripts().flat_map(|script| invoked(&script)));
        hollow.extend(
            ran.iter()
                .filter(|name| skipping.contains(name))
                .map(|name| format!("{}: {name}", job.name())),
        );
    }
    if hollow.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "a required job runs a recipe that says SKIPPED and passes when the command it needs is missing, so the job would pass having run nothing; run the gate recipe it wraps, which fails instead: {hollow:#?}"
        )
        .into())
    }
}

fn bracketed_values(source: &str, prefix: &str) -> Result<BTreeSet<String>, TestError> {
    let line = source
        .lines()
        .find_map(|line| line.trim().strip_prefix(prefix))
        .ok_or_else(|| format!("no `{prefix}` list"))?;
    let values = line
        .strip_prefix('[')
        .and_then(|line| line.strip_suffix(']'))
        .ok_or_else(|| format!("`{prefix}` is not an inline list"))?;
    Ok(values
        .split(',')
        .map(|value| value.trim().trim_matches('"').to_owned())
        .collect())
}

fn recipe_arguments(recipe: &Recipe, command: &str) -> BTreeSet<String> {
    recipe
        .body
        .iter()
        .filter_map(|line| line.strip_prefix(command))
        .filter_map(|arguments| arguments.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn mutation_scope_and_shards_agree_everywhere() {
    let result = check_mutation_scope_and_shards();
    assert!(result.is_ok(), "{result:?}");
}

fn check_mutation_scope_and_shards() -> Result<(), TestError> {
    let packages = bracketed_values(&read(".rust-mutants.toml")?, "packages = ")?;
    let products = BTreeSet::from([
        "jlreq".to_owned(),
        "jlreq-conformance".to_owned(),
        "jlreq-core".to_owned(),
    ]);
    if packages != products {
        return Err(format!("mutation packages are {packages:?}").into());
    }

    let justfile = read("Justfile")?;
    let recipes = recipes(&justfile);
    for name in ["_mutants", "_mutants-smoke"] {
        let recipe = recipes
            .get(name)
            .ok_or_else(|| format!("no `{name}` recipe"))?;
        if !recipe.body.iter().any(|line| {
            line.starts_with("RUSTFLAGS=")
                && line.contains("--cfg jlreq_lean_vectors")
                && line.contains("rust-mutants run")
        }) {
            return Err(format!("`{name}` does not compile the Lean vector tests").into());
        }
    }
    for (recipe, command) in [
        ("mutants", "just _mutants "),
        ("mutants-smoke", "just _mutants-smoke "),
    ] {
        let recipe = recipes
            .get(recipe)
            .ok_or_else(|| format!("no `{recipe}` recipe"))?;
        let arguments = recipe_arguments(recipe, command);
        if arguments != packages {
            return Err(format!("mutation recipe arguments are {arguments:?}").into());
        }
    }

    let shards = BTreeSet::from([
        "1".to_owned(),
        "2".to_owned(),
        "3".to_owned(),
        "4".to_owned(),
    ]);
    let path = ".github/workflows/mutants.yml";
    let workflow = read(path)?;
    ensure_eq!(
        bracketed_values(&workflow, "package: ")?,
        packages,
        "mutation packages"
    );
    ensure_eq!(
        bracketed_values(&workflow, "shard: ")?,
        shards,
        "mutation shards"
    );
    ensure!(
        workflow.contains("SHARD: ${{ matrix.shard }}/4")
            && workflow.contains("just _mutants \"$PACKAGE\" \"$SHARD\" \"$RUN_ID\""),
        "the manual workflow must pass the shard to the mutation runner"
    );
    Ok(())
}

/// Every `.rs` file under `directory`, leaving out build output, hidden directories such as `.git`, and whatever a link points at.
fn rust_sources(directory: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        let name = entry.file_name();
        let hidden = name
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "a path is not UTF-8"))?
            .starts_with('.');
        if kind.is_dir() && name != "target" && !hidden {
            rust_sources(&path, found)?;
        } else if kind.is_file() && path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    Ok(())
}

/// A let chain needs a newer parser than Rust 1.85.
#[derive(Default)]
struct LetChains(Vec<usize>);

impl<'ast> syn::visit::Visit<'ast> for LetChains {
    fn visit_expr_binary(&mut self, expression: &'ast syn::ExprBinary) {
        if matches!(expression.op, syn::BinOp::And(_)) {
            for side in [&*expression.left, &*expression.right] {
                if let syn::Expr::Let(binding) = side {
                    self.0.push(binding.let_token.span.start().line);
                }
            }
        }
        syn::visit::visit_expr_binary(self, expression);
    }
}

fn let_chain_lines(source: &str) -> io::Result<Vec<usize>> {
    use syn::visit::Visit as _;

    let syntax = xtask::syntax::parse_file(source).map_err(io::Error::other)?;
    let mut chains = LetChains::default();
    chains.visit_file(&syntax);
    chains.0.sort_unstable();
    Ok(chains.0)
}

#[test]
fn a_let_chain_can_start_or_end_with_a_condition() -> Result<(), TestError> {
    let source = "fn f() {
        if let Some(n) = read() && n > 0 {}
        if ready && let Ok(x) = parse() {}
        if let Some(n) = read() { if n > 0 {} }
        if ready && available() {}
    }";
    ensure!(let_chain_lines(source)? == [2, 3], "missed a let chain");
    Ok(())
}

#[test]
fn rust_185_crates_avoid_let_chains() -> Result<(), TestError> {
    const RUST_185: &str = r#"rust-version = "1.85""#;
    ensure!(
        read("Cargo.toml")?.lines().any(|line| line == RUST_185),
        "the conformance runner inherits the workspace Rust 1.85 requirement"
    );
    let mut sources = Vec::new();
    for (package, requirement) in [
        ("crates/jlreq-core", RUST_185),
        ("crates/jlreq-conformance", "rust-version.workspace = true"),
    ] {
        let manifest = read(&format!("{package}/Cargo.toml"))?;
        ensure!(
            manifest.lines().any(|line| line == requirement),
            "{package} must keep its Rust 1.85 requirement"
        );
        rust_sources(&root().join(package).join("src"), &mut sources)?;
    }
    sources.sort();
    let mut violations = Vec::new();
    for path in sources {
        let name = path
            .strip_prefix(root())
            .map_err(io::Error::other)?
            .display();
        let lines = let_chain_lines(&fs::read_to_string(&path)?)
            .map_err(|error| format!("{name}: {error}"))?;
        for line in lines {
            violations.push(format!("{name}:{line}"));
        }
    }
    ensure!(
        violations.is_empty(),
        "Rust 1.85 cannot parse let chains at {violations:#?}"
    );
    Ok(())
}

/// The one-based line of every `expect` attribute in `source` that gives no reason.
///
/// The source is lexed the way rustc lexes it, so an attribute written in a comment or a string is not one, and one written in a macro body is.
fn unexplained(source: &str) -> Result<Vec<usize>, TestError> {
    let tokens = TokenStream::from_str(source).map_err(|error| error.to_string())?;
    let mut found = Vec::new();
    attributes(tokens, &mut found);
    found.sort_unstable();
    Ok(found)
}

/// Walk `tokens` and every group inside them, reading each `#[…]` and `#![…]` as an attribute.
fn attributes(tokens: TokenStream, found: &mut Vec<usize>) {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    let mark = |back: usize, wanted: char| {
        back.checked_sub(1)
            .and_then(|at| trees.get(at))
            .is_some_and(
                |tree| matches!(tree, TokenTree::Punct(punct) if punct.as_char() == wanted),
            )
    };
    for (at, tree) in trees.iter().enumerate() {
        let TokenTree::Group(group) = tree else {
            continue;
        };
        let attribute = group.delimiter() == Delimiter::Bracket
            && (mark(at, '#')
                || (mark(at, '!') && at.checked_sub(1).is_some_and(|before| mark(before, '#'))));
        if attribute {
            expectations(group.stream(), found);
        }
        attributes(group.stream(), found);
    }
}

/// Within one attribute, every `expect(…)` at its head or inside a `cfg_attr(…)` that gives no reason.
fn expectations(tokens: TokenStream, found: &mut Vec<usize>) {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    for (at, tree) in trees.iter().enumerate() {
        let TokenTree::Ident(ident) = tree else {
            continue;
        };
        let leads = at
            .checked_sub(1)
            .and_then(|before| trees.get(before))
            .is_none_or(
                |before| matches!(before, TokenTree::Punct(punct) if punct.as_char() == ','),
            );
        if !leads {
            continue;
        }
        let list = match at.checked_add(1).and_then(|next| trees.get(next)) {
            Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis => {
                Some(group.stream())
            },
            _ => None,
        };
        if *ident == "cfg_attr" {
            if let Some(list) = list {
                expectations(list, found);
            }
        } else if *ident == "expect" && !list.is_some_and(gives_a_reason) {
            found.push(ident.span().start().line);
        }
    }
}

/// Whether an `expect` attribute's list says `reason = "…"` with something between the quotes.
fn gives_a_reason(list: TokenStream) -> bool {
    let trees: Vec<TokenTree> = list.into_iter().collect();
    trees.windows(3).any(|window| match window {
        [
            TokenTree::Ident(key),
            TokenTree::Punct(equals),
            TokenTree::Literal(text),
        ] => *key == "reason" && equals.as_char() == '=' && text.to_string() != "\"\"",
        _ => false,
    })
}

#[test]
fn an_expect_attribute_is_read_wherever_rustc_reads_one() -> Result<(), TestError> {
    ensure_eq!(unexplained("#[expect(dead_code)]\nfn f() {}\n")?, [1]);
    ensure!(
        unexplained("#[expect(dead_code, reason = \"read by the next phase\")]\nfn f() {}\n")?
            .is_empty()
    );
    ensure_eq!(
        unexplained("#[expect(dead_code, reason = \"\")]\nfn f() {}\n")?,
        [1],
        "an empty reason is no reason"
    );
    ensure_eq!(
        unexplained("//! A crate.\n\n#![cfg_attr(test, expect(clippy::panic))]\n")?,
        [3]
    );
    ensure_eq!(
        unexplained("fn f() {\n    #[expect(unused)]\n    let x = 1;\n}\n")?,
        [2]
    );
    ensure_eq!(
        unexplained("macro_rules! m {\n    () => { #[expect(unused)] fn g() {} };\n}\n")?,
        [2]
    );
    ensure!(
        unexplained("// #[expect(unused)]\nconst S: &str = \"#[expect(unused)]\";\n")?.is_empty(),
        "a comment and a string are not attributes"
    );
    ensure!(
        unexplained("#[allow(clippy::expect_used)]\nfn f() { x.expect(\"y\"); }\n")?.is_empty(),
        "a lint named for `expect` and a call to it are not the attribute"
    );
    Ok(())
}

#[test]
fn every_expect_attribute_in_the_tree_says_why() -> Result<(), TestError> {
    let mut sources = Vec::new();
    rust_sources(&root(), &mut sources)?;
    sources.sort();
    ensure!(
        sources.len() > 100,
        "found {} Rust source(s), which is not this tree",
        sources.len()
    );
    let mut silent = Vec::new();
    for path in &sources {
        let source = fs::read_to_string(path)?;
        let lines = unexplained(&source).map_err(|error| format!("{}: {error}", path.display()))?;
        let name = match path.strip_prefix(root()) {
            Ok(stripped) => stripped,
            Err(_) => path,
        }
        .display()
        .to_string();
        silent.extend(lines.into_iter().map(|line| format!("{name}:{line}")));
    }
    ensure!(
        silent.is_empty(),
        "an `expect` attribute says a lint fires here on purpose, and one without `reason = \"…\"` leaves the next reader to guess which purpose; say it: {silent:#?}"
    );
    Ok(())
}

#[test]
fn select_milestones_without_a_second_manifest_parser() {
    let source = read("Justfile").expect("Justfile");
    let list = recipes(&source);
    assert!(!list.contains_key("_manifest"));
    assert_eq!(
        list.get("_engine-milestone").expect("runner").body,
        ["cargo run --quiet -p xtask -- engine-milestone {{ quote(engine) }} {{ quote(m) }}"]
    );
    for name in ["haskell", "ocaml", "racket"] {
        let gate = list.get(&format!("{name}-gate")).expect("engine");
        assert_eq!(gate.body, [format!("just {name}-milestone current")]);
    }
}

#[test]
fn run_the_proof_canary_without_a_shell() {
    let list = recipes(&read("Justfile").expect("Justfile"));
    assert_eq!(
        list.get("lean-selftest-gate").expect("canary").body,
        ["cargo run --quiet -p xtask -- lean-selftest"]
    );
}

fn menu(source: &str) -> BTreeMap<String, String> {
    let mut items = BTreeMap::new();
    for (previous, line) in source.lines().zip(source.lines().skip(1)) {
        if line.starts_with([' ', '\t', '#', '[']) || line.contains(":=") {
            continue;
        }
        let Some((name, _)) = header(line) else {
            continue;
        };
        if previous != "[private]" && !name.starts_with('_') {
            items.insert(
                name,
                previous.strip_prefix("# ").unwrap_or_default().to_owned(),
            );
        }
    }
    items
}

#[test]
fn describe_every_listed_development_command() {
    let source = read("Justfile").expect("Justfile");
    let items = menu(&source);
    let listed = [
        "fmt",
        "lint",
        "check",
        "test",
        "verify",
        "ci",
        "doc",
        "examples",
        "derive",
        "generate",
        "engines",
        "conform",
        "conform-engines",
        "conform-documents",
        "conform-exhaustive",
        "diffcase",
        "census",
        "census-all",
        "mutants-smoke",
        "local-check",
        "release-check",
    ];
    assert_eq!(items.len(), listed.len());
    for name in listed {
        let summary = items.get(name).expect("listed recipe");
        assert!(summary.ends_with('.'));
        assert!(!summary.starts_with('('));
    }
}

#[test]
fn give_the_windows_documentation_build_its_own_timeout() {
    let config = read(".config/nextest.toml").expect("nextest profile");
    let mut overrides = config.split("[[profile.default.overrides]]");
    let defaults = overrides.next().expect("default profile");
    assert!(defaults.lines().any(|line| line
        == r#"slow-timeout = { period = "10s", terminate-after = 6, grace-period = "5s" }"#));
    let entries = overrides
        .filter_map(|section| section.split("\n[").next())
        .filter(|section| section.contains("examples::tests::the_gate_holds_over_this_repository"))
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 1);
    let entry = entries.first().expect("the example build");
    let settings = entry
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect::<BTreeSet<_>>();
    assert_eq!(
        settings,
        BTreeSet::from([
            "platform = 'cfg(windows)'",
            "filter = 'package(=xtask) & test(=examples::tests::the_gate_holds_over_this_repository)'",
            r#"slow-timeout = { period = "10s", terminate-after = 30, grace-period = "5s" }"#,
        ])
    );
}

#[test]
fn give_full_mutation_jobs_six_hours_and_keep_the_merge_limit() {
    let workflow = read(".github/workflows/mutants.yml").expect("mutation workflow");
    let jobs = workflow.split_once("\n  full:\n").expect("full job").1;
    let (full, result) = jobs.split_once("\n  result:\n").expect("result job");
    for (job, limit) in [(full, "360"), (result, "30")] {
        let limits = job
            .lines()
            .filter(|line| line.trim_start().starts_with("timeout-minutes:"))
            .collect::<Vec<_>>();
        assert_eq!(limits, [format!("    timeout-minutes: {limit}")]);
    }
}

#[test]
fn merge_only_the_four_shards_of_each_package() {
    let workflow = read(".github/workflows/mutants.yml").expect("mutation workflow");
    let matrix = bracketed_values(&workflow, "package: ").expect("package matrix");
    let result = workflow.split_once("\n  result:").expect("result job").1;
    let packages = result
        .lines()
        .map(str::trim)
        .filter_map(|line| line.strip_prefix("for package in ")?.strip_suffix("; do"))
        .flat_map(str::split_whitespace)
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    assert_eq!(packages, matrix);
    let merges = result
        .lines()
        .filter_map(|line| line.trim().strip_prefix("just mutants-merge "))
        .collect::<Vec<_>>();
    assert_eq!(
        merges,
        [r#""$GITHUB_RUN_ID-$package-?of4" "mutation-report-$package.json" || status=1"#]
    );
    assert!(result.contains("exit \"$status\""));
    assert!(result.contains("path: mutation-report-*.json"));
    assert!(result.contains("if-no-files-found: error"));
}
