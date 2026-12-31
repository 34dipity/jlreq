// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match the checked archives and their checksums to the release candidate.

use crate::{Gate, generate, process, repository, shared};
use std::{fs, io, path::Path};

pub(crate) const GATE: Gate = Gate {
    name: "release-state",
    purpose: "the release files agree on one candidate whose tag is still available",
    reference: "docs/RELEASING.md",
    run,
};

fn run(args: &[String]) -> io::Result<Vec<String>> {
    if !args.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected no arguments",
        ));
    }
    let root = shared::workspace_root()?;
    let mut violations = repository::release_ready_state_violations(&root)?;
    for required in [
        "docs/public-api.toml",
        "docs/generated/conformance-summary.md",
        "docs/error-codes.md",
        ".rust-mutants.toml",
        ".github/workflows/release.yml",
        ".github/workflows/release-check.yml",
    ] {
        if !root.join(required).is_file() {
            violations.push(format!("missing {required}"));
        }
    }
    if root.join("docs/api-1.0.toml").try_exists()? {
        violations.push("remove the obsolete docs/api-1.0.toml".to_owned());
    }
    let tag = format!("v{}", super::VERSION);
    let output = process::git(&root, &["tag", "--list", &tag])?;
    if !output.succeeded() {
        return Err(io::Error::other(output.stderr_text()?.to_owned()));
    }
    check_files(
        &root.join("target/dist"),
        super::VERSION,
        output.stdout_text()?,
        &mut violations,
    )?;
    let diff = process::git(
        &root,
        &[
            "diff",
            "--exit-code",
            "--",
            "crates/jlreq-core/src/generated",
            "data/manifest.toml",
            "docs/generated/conformance-summary.md",
        ],
    )?;
    if !diff.succeeded() {
        violations.push(format!(
            "generated files differ: {}{}",
            diff.stdout_text()?,
            diff.stderr_text()?
        ));
    }
    Ok(violations)
}

fn check_files(
    dist: &Path,
    version: &str,
    tags: &str,
    violations: &mut Vec<String>,
) -> io::Result<()> {
    if !tags.is_empty() {
        violations.push(format!("v{version} already exists"));
    }
    let name = format!("jlreq-{version}-crates.sha256");
    let manifest = fs::read_to_string(dist.join(&name))?;
    let mut listed = manifest
        .lines()
        .map(|line| line.replacen(" *", "  ", 1))
        .collect::<Vec<_>>();
    let mut expected = Vec::new();
    for package in super::PRODUCTS {
        let archive = format!("{package}-{version}.crate");
        let bytes = fs::read(dist.join(&archive))?;
        expected.push(format!("{}  {archive}", generate::sha256(&bytes)));
    }
    listed.sort_unstable();
    expected.sort_unstable();
    if listed != expected {
        violations.push(format!(
            "{name} must list each candidate crate once with its SHA-256 checksum"
        ));
    }
    Ok(())
}
