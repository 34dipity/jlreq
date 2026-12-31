// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! That the workflows install what the rest of the tree pins, at the versions it pins them, and that the one status a merge waits for is not passed by a job that never ran.
//!
//! A version is written in several places here: `rust-toolchain.toml` and `mise.toml` for a developer, and an action's inputs for a runner.
//! A bot that bumps an action bumps one of those places, and nothing said the others had to follow, so CI could check the tree with one release of a tool while every developer checked it with another.
//!
//! Every check here reads configuration as text and starts no process.

mod check_support;

use check_support::{ensure, ensure_eq};

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use xtask::workflow::{self, Step, Workflow};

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

impl From<&str> for TestError {
    fn from(error: &str) -> Self {
        Self::Violation(error.to_owned())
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

/// The project aggregate whose success the required status bridge preserves.
const AGGREGATOR: &str = "ci-required";

/// The condition that leaves a job out of a release check of selected recipes.
const COMPLETE_RUN: &str = "inputs.recipes == ''";

/// Names `taiki-e/install-action` gives a tool that are not the name `mise.toml` pins it under.
const INSTALLER_NAMES: [(&str, &str); 3] = [
    ("nextest", "cargo:cargo-nextest"),
    ("taplo-cli", "taplo"),
    ("typos-cli", "typos"),
];

/// Tools `mise.toml` pins that no workflow installs, each with why none needs to.
///
/// `rust` is not among them: every stable job installs it, and `every_stable_toolchain_is_the_release_rust_toolchain_toml_pins` holds that pin.
const LOCAL_ONLY: [(&str, &str); 4] = [
    (
        "opam",
        "the OCaml setup action manages its own switch on the release runner",
    ),
    (
        "committed",
        "the commit hook and the local range check validate commit messages",
    ),
    (
        "cargo-binstall",
        "it is how mise installs the `cargo:` tools, which a workflow installs through `taiki-e/install-action` instead",
    ),
    (
        "lefthook",
        "it installs the git hooks, and a runner runs none",
    ),
];

/// Workflow fields that select the reference compilers and the Lean installer.
const ENGINE_PINS: [&str; 5] = [
    "ocaml-compiler",
    "RACKET_VERSION",
    "ELAN_VERSION",
    "ghc-version",
    "cabal-version",
];

/// The directory above this crate's own, which is the repository root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// One file of the repository, named by its path from the root.
fn read(name: &str) -> Result<String, TestError> {
    fs::read_to_string(root().join(name)).map_err(|error| format!("{name}: {error}").into())
}

/// Every workflow, as its file name and its text, in name order.
fn workflows() -> Result<Vec<(String, String)>, TestError> {
    Ok(workflow::sources(&root())?)
}

/// Every key of one table of a TOML file whose value is a quoted string, with that string.
///
/// A hand-written reader rather than a TOML dependency: `xtask` holds its dependencies to two, and these files state each pin on one line.
fn table(text: &str, name: &str) -> BTreeMap<String, String> {
    let header = format!("[{name}]");
    let mut inside = false;
    let mut found = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == header;
            continue;
        }
        if !inside {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if let Some(quoted) = value
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        {
            found.insert(key.trim().trim_matches('"').to_owned(), quoted.to_owned());
        }
    }
    found
}

/// Every tool `mise.toml` pins, by the name it pins it under.
fn mise() -> Result<BTreeMap<String, String>, TestError> {
    let tools = table(&read("mise.toml")?, "tools");
    if tools.len() < 5 {
        return Err(format!("mise.toml pins {tools:?}, which is not the file this reads").into());
    }
    Ok(tools)
}

/// Whether `reference` names one commit of an action: `owner/repository[/path]@` and forty lowercase hexadecimal digits.
fn pinned(reference: &str) -> bool {
    reference.split_once('@').is_some_and(|(action, commit)| {
        action.split('/').filter(|part| !part.is_empty()).count() >= 2
            && commit.len() == 40
            && commit
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

#[test]
fn only_ci_runs_automatically_for_pull_requests_and_merge_groups() -> Result<(), TestError> {
    for (file, source) in workflows()? {
        let events: Vec<_> = source
            .lines()
            .skip_while(|line| *line != "on:")
            .skip(1)
            .take_while(|line| line.is_empty() || line.starts_with(' '))
            .filter_map(|line| line.strip_prefix("  "))
            .filter(|field| !field.starts_with([' ', '#']))
            .collect();
        let expected: &[&str] = match file.as_str() {
            "ci.yml" => &["pull_request:", "merge_group:", "workflow_dispatch:"],
            "mutants.yml" => &["workflow_dispatch:", "workflow_call:"],
            _ => &["workflow_dispatch:"],
        };
        ensure_eq!(events, expected, "unexpected triggers in {file}");
    }
    Ok(())
}

#[test]
fn a_reference_names_one_commit_or_it_is_not_pinned() {
    assert!(pinned(
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"
    ));
    assert!(pinned(
        "github/codeql-action/init@db488ddef3bf6cb639b32c2e9a7c0a7ea8271d28"
    ));
    assert!(!pinned("actions/checkout@v7"), "a tag moves");
    assert!(!pinned("actions/checkout@main"), "a branch moves");
    assert!(
        !pinned("actions/checkout"),
        "an action named with no reference follows its default branch"
    );
    assert!(
        !pinned("actions/checkout@3D3C42E5AAC5BA805825DA76410C181273BA90B1"),
        "Git writes a commit in lowercase"
    );
    assert!(
        !pinned("actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b"),
        "an abbreviated commit is a prefix another commit can share"
    );
}

#[test]
fn every_checkout_discards_its_credentials() -> Result<(), TestError> {
    let mut persisted = Vec::new();
    for (file, source) in workflows()? {
        let workflow = Workflow::parse(&source);
        for job in workflow.jobs() {
            let checks_out =
                !job.steps().is_empty() && !matches!(job.name(), AGGREGATOR | "required");
            let expected = usize::from(checks_out);
            ensure_eq!(
                job.using("actions/checkout@").count(),
                expected,
                "checkout count in {file} {}",
                job.name()
            );
            for step in job.using("actions/checkout@") {
                if !step.discards_checkout_credentials() {
                    persisted.push(format!("{file}: {}", job.name()));
                }
            }
        }
    }
    if persisted.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "checkout leaves a credential available to later steps; set `persist-credentials: false`: {persisted:#?}"
        )
        .into())
    }
}

#[test]
fn every_action_a_workflow_uses_is_pinned_to_one_commit_and_says_which_release()
-> Result<(), TestError> {
    let mut loose = Vec::new();
    let mut commits: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (file, source) in workflows()? {
        for (number, line) in (1_usize..).zip(source.lines()) {
            let (_, text) = workflow::keyed(line);
            let Some(rest) = text.strip_prefix("uses:") else {
                continue;
            };
            let (reference, release) = rest.split_once(" #").unwrap_or((rest, ""));
            let reference = reference.trim();
            if reference.starts_with("./") {
                continue;
            }
            let place = format!("{file}:{number}");
            if !pinned(reference) || release.trim().is_empty() {
                loose.push(format!("{place}: {reference}"));
                continue;
            }
            if let Some((action, commit)) = reference.split_once('@') {
                let repository: Vec<&str> = action.split('/').take(2).collect();
                commits
                    .entry(repository.join("/"))
                    .or_default()
                    .insert(commit.to_owned());
            }
        }
    }
    for name in [
        "actions/checkout",
        "taiki-e/install-action",
        "haskell-actions/setup",
    ] {
        ensure!(commits.contains_key(name), "missing pinned action {name}");
    }
    ensure!(
        loose.is_empty(),
        "an action is used by a tag, a branch or an abbreviated commit, any of which can come to name other code without this tree changing, or by a commit with no comment saying which release it is; pin the full commit and name its release in a trailing comment: {loose:#?}"
    );
    let split: Vec<(&String, &BTreeSet<String>)> = commits
        .iter()
        .filter(|(_, pinned)| pinned.len() > 1)
        .collect();
    ensure!(
        split.is_empty(),
        "one action is pinned to several commits across the workflows, which is what a bump that reached one file and not another leaves behind: {split:#?}"
    );
    Ok(())
}

#[test]
fn every_stable_toolchain_is_the_release_rust_toolchain_toml_pins() -> Result<(), TestError> {
    let channel = table(&read("rust-toolchain.toml")?, "toolchain")
        .remove("channel")
        .ok_or("rust-toolchain.toml names no channel")?;
    ensure!(
        channel.split('.').count() == 3,
        "rust-toolchain.toml pins `{channel}`, which is not one release"
    );
    ensure_eq!(
        mise()?.get("rust"),
        Some(&channel),
        "mise.toml's `rust` is what picks the compiler under `mise exec`, because mise exports RUSTUP_TOOLCHAIN and rustup ranks that above rust-toolchain.toml"
    );
    for (file, source) in workflows()? {
        let workflow = Workflow::parse(&source);
        for job in workflow.jobs() {
            let mut installed = BTreeSet::new();
            for step in job.using("dtolnay/rust-toolchain@") {
                installed.insert(step.value("toolchain").unwrap_or_default());
            }
            for script in job.scripts() {
                for line in script
                    .lines()
                    .filter_map(|line| line.trim().strip_prefix("rustup toolchain install "))
                {
                    let version = line.split_whitespace().next().unwrap_or_default();
                    if version == xtask::MIRI_TOOLCHAIN && file == "release-check.yml" {
                        ensure!(line.ends_with("--component miri"), "missing Miri in {file}");
                    }
                    installed.insert(version.to_owned());
                }
            }
            let expected = match (file.as_str(), job.name()) {
                ("ci.yml", AGGREGATOR | "required")
                | ("codeql.yml", "analyze")
                | ("release-check.yml", "mutants") => BTreeSet::new(),
                ("fuzz-scheduled.yml", "fuzz") => {
                    BTreeSet::from([xtask::MIRI_TOOLCHAIN.to_owned()])
                },
                ("release-check.yml", "gates") => {
                    BTreeSet::from([channel.clone(), xtask::MIRI_TOOLCHAIN.to_owned()])
                },
                _ => BTreeSet::from([channel.clone()]),
            };
            ensure_eq!(
                installed,
                expected,
                "Rust versions in {file} {}",
                job.name()
            );
        }
    }
    Ok(())
}

/// The name `mise.toml` pins a tool under, given the name `taiki-e/install-action` knows it by.
fn pinned_as(tools: &BTreeMap<String, String>, installed: &str) -> String {
    if let Some((_, pin)) = INSTALLER_NAMES.iter().find(|(name, _)| *name == installed) {
        return (*pin).to_owned();
    }
    let crate_name = format!("cargo:{installed}");
    if tools.contains_key(&crate_name) {
        crate_name
    } else {
        installed.to_owned()
    }
}

/// The tool an action is, when it is one `mise.toml` pins, and the release its trailing comment names.
///
/// `crate-ci/typos` is the tool `typos` itself, at the release its pinned commit is, so the comment is the version a runner checks the tree with.
fn tool_action(
    tools: &BTreeMap<String, String>,
    step: &Step<'_>,
) -> Option<(String, Option<String>)> {
    let (reference, release) = step.annotated_value("uses")?;
    let (action, _) = reference.split_once('@')?;
    let tool = action.split('/').nth(1)?;
    tools.contains_key(tool).then(|| {
        let version = release
            .and_then(|release| release.strip_prefix('v'))
            .map(str::to_owned);
        (tool.to_owned(), version)
    })
}

/// Every version a workflow installs a tool at: the file, the name `mise.toml` pins it under, and the version or `None` for a tool given none.
fn installs(
    tools: &BTreeMap<String, String>,
) -> Result<Vec<(String, String, Option<String>)>, TestError> {
    let mut found = Vec::new();
    for (file, source) in workflows()? {
        let workflow = Workflow::parse(&source);
        for job in workflow.jobs() {
            for step in job.steps() {
                if let Some((tool, version)) = tool_action(tools, step) {
                    found.push((file.clone(), tool, version));
                }
            }
            for step in job.using("taiki-e/install-action@") {
                let listed = step.value("tool").unwrap_or_default();
                for entry in listed
                    .split([',', '\n'])
                    .map(str::trim)
                    .filter(|entry| !entry.is_empty())
                {
                    let (name, version) = match entry.split_once('@') {
                        Some((name, version)) => (name, Some(version.to_owned())),
                        None => (entry, None),
                    };
                    found.push((file.clone(), pinned_as(tools, name), version));
                }
            }
            for step in job.using("haskell-actions/setup@") {
                let ghc = step
                    .value("ghc-version")
                    .map(|version| format!("ref:{version}"));
                found.push((file.clone(), "ghc".to_owned(), ghc));
                found.push((
                    file.clone(),
                    "cabal".to_owned(),
                    step.value("cabal-version"),
                ));
            }
            for step in job.using("Bogdanp/setup-racket@") {
                ensure_eq!(
                    step.value("version").as_deref(),
                    Some("${{ env.RACKET_VERSION }}"),
                    "Racket must use its declared version"
                );
                let version = source
                    .lines()
                    .find_map(|line| line.trim().strip_prefix("RACKET_VERSION: "))
                    .map(|value| value.trim_matches('"').to_owned());
                found.push((file.clone(), "racket".to_owned(), version));
            }
            for step in job.using("astral-sh/setup-uv@") {
                found.push((file.clone(), "uv".to_owned(), step.value("version")));
            }
            for step in job.steps() {
                if let Some(version) = step.value("ACTIONLINT_VERSION") {
                    found.push((file.clone(), "actionlint".to_owned(), Some(version)));
                }
                if let Some(version) = step.value("Z3_VERSION") {
                    found.push((
                        file.clone(),
                        "github:Z3Prover/z3".to_owned(),
                        Some(format!("z3-{version}")),
                    ));
                }
            }
        }
    }
    Ok(found)
}

#[test]
fn every_tool_a_workflow_installs_is_the_version_mise_pins() -> Result<(), TestError> {
    let tools = mise()?;
    let installs = installs(&tools)?;
    let adrift: Vec<String> = installs
        .iter()
        .filter(|(_, name, version)| version.is_none() || tools.get(name) != version.as_ref())
        .map(|(file, name, version)| {
            format!(
                "{file}: {name} at {version:?}, where mise.toml pins {:?}",
                tools.get(name)
            )
        })
        .collect();
    ensure!(
        adrift.is_empty(),
        "a workflow installs a tool at a version mise.toml does not pin, or at none, so CI answers with a release no developer runs; install the pinned one: {adrift:#?}"
    );

    let named: BTreeSet<&str> = installs.iter().map(|(_, name, _)| name.as_str()).collect();
    let unaccounted: Vec<&String> = tools
        .keys()
        .filter(|name| *name != "rust")
        .filter(|name| !named.contains(name.as_str()))
        .filter(|name| !LOCAL_ONLY.iter().any(|(local, _)| local == name))
        .collect();
    ensure!(
        unaccounted.is_empty(),
        "mise.toml pins a tool no workflow installs; install it where CI needs it, or say in `LOCAL_ONLY` why CI does not: {unaccounted:?}"
    );
    for (local, why) in LOCAL_ONLY {
        ensure!(
            tools.contains_key(local),
            "`LOCAL_ONLY` names `{local}`, which mise.toml no longer pins"
        );
        ensure!(
            !named.contains(local),
            "`LOCAL_ONLY` says no workflow installs `{local}` ({why}), and one does now"
        );
    }
    Ok(())
}

#[test]
fn every_engine_toolchain_is_one_version_in_every_workflow() -> Result<(), TestError> {
    let sources = workflows()?;
    for key in ENGINE_PINS {
        let label = format!("{key}:");
        let mut versions: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (file, source) in &sources {
            for (number, line) in (1_usize..).zip(source.lines()) {
                let (_, text) = workflow::keyed(line);
                if let Some(version) = text.strip_prefix(&label) {
                    versions
                        .entry(version.trim().trim_matches('"').to_owned())
                        .or_default()
                        .push(format!("{file}:{number}"));
                }
            }
        }
        ensure_eq!(
            versions.len(),
            1,
            "expected one version for {key} across workflows, found {versions:#?}"
        );
    }
    Ok(())
}

#[test]
fn release_packaging_waits_for_every_gate() {
    let source = read(".github/workflows/release-check.yml").expect("the workflow is readable");
    let workflow = Workflow::parse(&source);
    let jobs = workflow.jobs();
    let after_acceptance = |name: &str| matches!(name, "acceptance" | "crates" | "binaries");
    let gates: BTreeSet<&str> = jobs
        .iter()
        .map(workflow::Job::name)
        .filter(|name| !after_acceptance(name))
        .collect();
    for gate in ["gates", "coverage", "kani", "mutants"] {
        assert!(gates.contains(gate), "{gate}");
    }
    for job in jobs {
        let waits: BTreeSet<&str> = job.needs().iter().copied().collect();
        let condition = job.condition();
        let (dependencies, selected) = match job.name() {
            "gates" => (BTreeSet::new(), Some("inputs.recipes != 'kani'")),
            "coverage" => (
                BTreeSet::from(["gates"]),
                Some(
                    "inputs.recipes == '' || contains(format(' {0} ', inputs.recipes), ' coverage ')",
                ),
            ),
            "kani" => (
                BTreeSet::new(),
                Some("inputs.recipes == '' || contains(format(' {0} ', inputs.recipes), ' kani ')"),
            ),
            "acceptance" => (gates.clone(), Some(COMPLETE_RUN)),
            "crates" | "binaries" => (BTreeSet::from(["acceptance"]), None),
            _ => (BTreeSet::new(), Some(COMPLETE_RUN)),
        };
        assert_eq!(waits, dependencies, "{}", job.name());
        assert_eq!(condition.as_deref(), selected, "{}", job.name());
    }
}

#[test]
fn a_failed_fuzz_run_keeps_the_input_that_failed() {
    for (file, name) in [
        ("fuzz-scheduled.yml", "fuzz"),
        ("release-check.yml", "gates"),
    ] {
        let source = read(&format!(".github/workflows/{file}")).expect("the workflow is readable");
        let workflow = Workflow::parse(&source);
        let kept: Vec<_> = workflow
            .jobs()
            .iter()
            .filter(|job| job.name() == name)
            .flat_map(|job| job.using("actions/upload-artifact@"))
            .filter(|step| {
                step.value("path").as_deref() != Some("target/llvm-cov-target/readers-*.profraw")
            })
            .map(|step| (step.value("if"), step.value("path")))
            .collect();
        let expected = ["failure()", "fuzz/artifacts/"].map(|value| Some(value.to_owned()));
        assert_eq!(kept, [<(_, _)>::from(expected)], "{file}");
    }
}

#[test]
fn release_requires_a_successful_acceptance_job_before_downloading_artifacts() {
    let check = read(".github/workflows/release-check.yml").expect("the workflow is readable");
    assert!(
        check.contains("  acceptance:\n    name: release candidate\n"),
        "the acceptance job must carry the name checked at publication"
    );
    let release = read(".github/workflows/release.yml").expect("the workflow is readable");
    let (before, _) = release
        .split_once("uses: actions/download-artifact@")
        .expect("missing release artifact download");
    let mut lines = before.lines().map(str::trim);
    for required in [
        r#"test "$(jq -r .path <<<"$run")" = ".github/workflows/release-check.yml""#,
        r#"jobs=$(gh api --paginate "repos/$GITHUB_REPOSITORY/actions/runs/$RELEASE_CHECK_RUN_ID/jobs?filter=latest&per_page=100")"#,
        r#"jq -se '[.[].jobs[] | select(.name == "release candidate") | .conclusion] == ["success"]' <<<"$jobs" >/dev/null"#,
    ] {
        assert_eq!(
            lines.find(|line| *line == required),
            Some(required),
            "missing release check before download"
        );
    }
}

#[test]
fn release_acceptance_keeps_the_other_two_test_platforms() -> Result<(), TestError> {
    let source = read(".github/workflows/release-check.yml")?;
    let workflow = Workflow::parse(&source);
    let platforms = workflow
        .jobs()
        .iter()
        .find(|job| job.name() == "platform-tests")
        .ok_or("missing release platform tests")?;
    ensure!(
        platforms.scripts().any(|script| {
            script.starts_with("rustup toolchain install ") && script.contains("--component clippy")
        }),
        "the indexing budget test needs Clippy on both release platforms"
    );
    ensure!(
        platforms.condition().as_deref() == Some(COMPLETE_RUN)
            && source.contains("os: [windows-latest, macos-latest]")
            && platforms.steps().iter().any(|step| {
                step.value("run").as_deref() == Some("just test-ci")
                    && step.value("if").is_none()
                    && step.value("continue-on-error").is_none()
            }),
        "release verification must test Windows and macOS"
    );
    Ok(())
}

#[test]
fn the_only_required_job_runs_the_ci_recipe() -> Result<(), TestError> {
    let source = read(CI)?;
    let workflow = Workflow::parse(&source);
    let [linux, aggregate, required] = workflow.jobs() else {
        return Err("CI must contain one Linux job and two status checks".into());
    };
    ensure_eq!(linux.name(), "linux", "unexpected CI runner");
    ensure_eq!(
        linux.using("haskell-actions/setup@").count(),
        1,
        "CI requires GHC"
    );
    ensure_eq!(aggregate.name(), AGGREGATOR, "missing project aggregate");
    ensure_eq!(
        required.name(),
        "required",
        "missing branch protection check"
    );
    ensure_eq!(aggregate.needs(), ["linux"], "unexpected required job");
    ensure_eq!(
        required.needs(),
        [AGGREGATOR],
        "unexpected status dependency"
    );
    let commands: Vec<_> = linux
        .scripts()
        .filter(|script| script.starts_with("just "))
        .collect();
    ensure_eq!(commands, ["just ci"], "CI must run exactly one recipe");
    Ok(())
}

#[test]
fn release_notes_uses_the_rust_gate() {
    let script = read("scripts/finalize-release.sh").expect("the script is readable");
    assert!(script.ends_with("exec cargo run --quiet --locked -p xtask -- release-notes \"$@\"\n"));
}

#[test]
fn release_state_uses_the_rust_gate() {
    let script = read("scripts/verify-release-state.sh").expect("the script is readable");
    assert!(script.ends_with("exec cargo run --quiet --locked -p xtask -- release-state \"$@\"\n"));
}

#[test]
fn release_semver_uses_the_rust_gate() {
    let script = read("scripts/check-semver.sh").expect("the script is readable");
    assert!(
        script.ends_with("exec cargo run --quiet --locked -p xtask -- release-semver \"$@\"\n")
    );
}

#[test]
fn binary_archives_use_the_workspace_version() {
    let source = read("scripts/package-binaries.sh").expect("the packaging script is readable");
    assert!(source.contains("cargo pkgid --locked -p xtask"));
    assert!(source.contains("version=${package_id##*#}\nversion=${version##*@}"));
    assert!(!source.contains(env!("CARGO_PKG_VERSION")));

    assert!(source.contains("sha256sum --binary"));
    assert!(source.contains("shasum -a 256 --binary"));
}

#[test]
fn crate_checksums_use_the_workspace_version() {
    let source = read("scripts/verify-crates.sh").expect("the crate script is readable");
    assert!(source.contains("cargo pkgid --locked -p xtask"));
    assert!(source.contains("version=${package_id##*#}\nversion=${version##*@}"));
    assert!(source.contains("jlreq-${version}-crates.sha256"));
}

#[test]
fn every_checked_crate_and_binary_uses_the_workspace_version() {
    let source = read(".github/workflows/release-check.yml").expect("read the candidate workflow");
    assert_eq!(
        source
            .matches("package_id=$(cargo pkgid --locked -p xtask)")
            .count(),
        2
    );
    assert_eq!(
        source
            .matches(".metadata.component.version == $version")
            .count(),
        2
    );
    assert_eq!(
        source
            .matches("VERSION: ${{ steps.candidate.outputs.version }}")
            .count(),
        2
    );
    for name in ["jlreq", "jlreq-core", "jlreq-conformance"] {
        let stem = format!("target/dist/{name}-${{{{ steps.candidate.outputs.version }}}}");
        assert!(source.contains(&format!(
            "subject-path: {stem}.crate\n          sbom-path: {stem}.cdx.json"
        )));
    }
    assert!(source.contains("subject-path: target/dist/*.crate\n"));
    assert!(source.contains("sbom-path: target/dist/jlreq-${{ steps.candidate.outputs.version }}-${{ matrix.target }}.cdx.json"));
}

#[test]
fn a_candidate_must_come_from_main_before_the_workflow_runs_it() {
    let workflow = read(".github/workflows/release.yml").expect("read the publication workflow");
    let (checkout, rest) = workflow
        .split_once("rustup toolchain install")
        .expect("install Rust after checkout");
    for check in [
        r#"test "$GITHUB_REF" = refs/heads/main"#,
        r#"test "$(git rev-parse HEAD)" = "$CANDIDATE_COMMIT""#,
        r#"git merge-base --is-ancestor "$CANDIDATE_COMMIT" refs/remotes/origin/main"#,
    ] {
        assert!(checkout.contains(check));
    }
    let (before, _) = rest
        .split_once("actions/download-artifact@")
        .expect("download checked archives");
    for check in [
        "cargo pkgid --locked -p xtask",
        r#"test "$(jq -r .head_branch <<<"$run")" = main"#,
        r#"test "$(jq -r .event <<<"$run")" = workflow_dispatch"#,
        r#"test "$(jq -r .head_repository.full_name <<<"$run")" = "$GITHUB_REPOSITORY""#,
    ] {
        assert!(before.contains(check));
    }
}

#[test]
fn a_release_checks_each_archive_before_requesting_a_token() {
    let workflow = read(".github/workflows/release.yml").expect("read the publication workflow");
    let (checks, _) = workflow
        .split_once("uses: rust-lang/crates-io-auth-action@")
        .expect("request a publication token");
    assert!(checks.contains("attestations: read"));
    assert!(checks.contains("run: bash scripts/verify-release-artifacts.sh"));
    let recipes = read("Justfile").expect("read the recipes");
    assert!(recipes.contains("scripts/verify-release-artifacts.sh"));
    assert!(!recipes.contains(env!("CARGO_PKG_VERSION")));
    let script = read("scripts/verify-release-artifacts.sh").expect("read the verification script");
    for requirement in [
        "set -euo pipefail",
        r#"--repo "${GITHUB_REPOSITORY}""#,
        r#"--signer-workflow "${GITHUB_REPOSITORY}/.github/workflows/release-check.yml""#,
        r#"--source-ref refs/heads/main --source-digest "${CANDIDATE_COMMIT}""#,
        r#"--signer-digest "${CANDIDATE_COMMIT}" --deny-self-hosted-runners"#,
        "--predicate-type https://cyclonedx.org/bom",
        ".verificationResult.statement.predicate == $sbom[0]",
        r#"verify_archive "${stem}.crate" "${stem}.cdx.json""#,
        r#"verify_archive "${archive}" "${stem}.cdx.json""#,
    ] {
        assert!(script.contains(requirement));
    }
}
