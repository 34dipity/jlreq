// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The strictness lints, held to their catalogue, their fixtures and this tree from outside the crate.
//!
//! The kinds are declared once in the code, and `docs/design/strictness.md` and the fixtures under `xtask/tests/lints/` say the same thing a second time for a reader.
//! These tests hold the second saying to the first, in both directions, through the same checks the gate runs.

mod check_support;

use check_support::{ensure, ensure_eq};

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use xtask::lints::{
    Kind, Status, document_violations, fixture_path, fixture_violations, scan_source,
};

/// The repository root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf)
}

/// The label and status cells of every catalogue row that names a kind.
fn rows(document: &str) -> Vec<(String, String)> {
    document
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let label = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
            Some((label.to_owned(), (*cells.get(4)?).to_owned()))
        })
        .collect()
}

#[test]
fn the_catalogue_lists_every_kind_once_with_the_status_its_family_gives_it()
-> Result<(), Box<dyn Error>> {
    let document = fs::read_to_string(root().join("docs/design/strictness.md"))?;
    let violations = document_violations(&document);
    ensure!(violations.is_empty(), "{violations:#?}");

    let listed = rows(&document);
    let labels: BTreeSet<&str> = listed.iter().map(|(label, _)| label.as_str()).collect();
    let declared: BTreeSet<&str> = Kind::ALL.iter().map(|kind| kind.label()).collect();
    ensure_eq!(
        labels,
        declared,
        "every row is a kind and every kind has a row"
    );
    ensure_eq!(listed.len(), Kind::ALL.len(), "no kind has two rows");
    for (label, status) in &listed {
        let kind = Kind::from_label(label).ok_or("a listed label names a kind")?;
        ensure_eq!(status, kind.status().label(), "`{label}`");
    }
    Ok(())
}

#[test]
fn every_enforced_kind_has_fixtures_that_refuse_it_and_accept_its_remedy()
-> Result<(), Box<dyn Error>> {
    let root = root();
    let violations = fixture_violations(&root)?;
    ensure!(violations.is_empty(), "{violations:#?}");

    let enforced: Vec<Kind> = Kind::ALL
        .iter()
        .copied()
        .filter(|kind| kind.status() == Status::Enforced)
        .collect();
    ensure!(!enforced.is_empty());
    for kind in enforced {
        let directory = format!("xtask/tests/lints/{kind}");
        {
            let refused = fs::read_to_string(root.join(&directory).join("refused.rs.in"))?;
            let scanned = scan_source(&root, fixture_path(&refused), &refused)?;
            ensure!(
                !scanned.findings.is_empty(),
                "{directory}/refused.rs.in yields nothing"
            );
            ensure!(
                scanned.findings.iter().all(|finding| finding.kind == kind),
                "{directory}/refused.rs.in yields another kind: {:#?}",
                scanned.findings
            );
            ensure!(scanned.refusals.is_empty(), "{:#?}", scanned.refusals);
        }
        {
            let accepted = fs::read_to_string(root.join(&directory).join("accepted.rs.in"))?;
            let scanned = scan_source(&root, fixture_path(&accepted), &accepted)?;
            ensure!(scanned.findings.is_empty(), "{:#?}", scanned.findings);
            ensure!(scanned.refusals.is_empty(), "{:#?}", scanned.refusals);
        }
    }
    Ok(())
}

#[test]
fn a_pending_kind_has_no_fixtures() {
    for kind in Kind::ALL
        .iter()
        .filter(|kind| kind.status() == Status::Pending)
    {
        let directory = root().join("xtask/tests/lints").join(kind.label());
        assert!(
            fs::metadata(&directory).is_err(),
            "`{kind}` is pending and has {}",
            directory.display()
        );
    }
}

/// Run through the table the way the command line runs it, the lints gate holds over this tree: its universe, its ledger, its ceiling, its catalogue and its fixtures.
#[test]
fn the_lints_gate_holds_over_this_tree() -> Result<(), Box<dyn Error>> {
    let lints = xtask::gate("lints").ok_or("no lints gate")?;
    let violations = (lints.run)(&[])?;
    ensure!(violations.is_empty(), "{violations:#?}");
    Ok(())
}

#[test]
fn lint_checks_every_target_once_per_feature_selection() {
    let plan = xtask::command(std::ffi::OsStr::new("just"), &[])
        .args(["--color", "never", "--dry-run", "lint"])
        .output()
        .expect("the lint recipe");
    let commands = std::str::from_utf8(&plan.stderr).expect("UTF-8 commands");
    assert!(plan.status.success(), "{commands}");
    assert_eq!(
        commands.lines().collect::<Vec<_>>(),
        [
            "cargo clippy --workspace --all-targets --all-features -- -D warnings",
            "cargo clippy --workspace --all-targets --no-default-features -- -D warnings",
        ]
    );
    assert!(xtask::gate("strict-clippy").is_none());
}

#[test]
fn design_checks_the_repository_without_repeating_compiler_lints() {
    let plan = xtask::command(std::ffi::OsStr::new("just"), &[])
        .args(["--color", "never", "--dry-run", "design"])
        .output()
        .expect("the design recipe");
    let commands = std::str::from_utf8(&plan.stderr).expect("UTF-8 commands");
    assert!(plan.status.success(), "{commands}");
    let tasks = commands
        .lines()
        .filter_map(|line| line.split(" -- ").nth(1));
    let names = tasks.collect::<Vec<_>>();
    assert_eq!(names.iter().filter(|&&name| name == "lints").count(), 1);
    assert!(!names.contains(&"panics"));
    assert!(xtask::gate("panics").is_none());
    assert!(!names.contains(&"placeholder"));
    assert!(xtask::gate("placeholder").is_none());
}

#[test]
fn the_lints_command_reports_the_core_sources_it_checks() {
    let run = xtask::command(std::ffi::OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
        .arg("lints")
        .output()
        .expect("run lints");
    let output = std::str::from_utf8(&run.stdout).expect("UTF-8 output");
    let errors = std::str::from_utf8(&run.stderr).expect("UTF-8 diagnostics");
    assert!(run.status.success(), "{output}\n{errors}");
    assert_eq!(output.matches("core crate(s)").count(), 1, "{output}");
}

#[test]
fn rule_help_points_to_the_source_policies() {
    for (command, policy) in [
        ("comments", "docs/design/comments.md"),
        ("lints", "docs/design/strictness.md"),
    ] {
        let help = xtask::command(std::ffi::OsStr::new("just"), &[])
            .args(["--color", "never", "--show", command])
            .output()
            .expect("show recipe");
        assert!(help.status.success());
        let summary = std::str::from_utf8(&help.stdout).expect("UTF-8 help");
        assert!(summary.contains(policy));
        assert!(!summary.contains("ledger"));
        assert!(!summary.contains("debt"));
    }
}
