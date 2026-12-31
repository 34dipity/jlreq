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
        if !repository::path_is_file(&root.join(required))? {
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
    let manifest = fs::read_to_string(dist.join(&name))
        .map_err(|error| io::Error::new(error.kind(), format!("{name}: {error}")))?;
    let mut listed = manifest
        .lines()
        .map(|line| line.replacen(" *", "  ", 1))
        .collect::<Vec<_>>();
    let mut expected = Vec::new();
    for package in super::PRODUCTS {
        let archive = format!("{package}-{version}.crate");
        let bytes = fs::read(dist.join(&archive))
            .map_err(|error| io::Error::new(error.kind(), format!("{archive}: {error}")))?;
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

#[cfg(test)]
mod tests {
    use crate::write::{self, Scratch};
    use std::io;

    #[test]
    fn a_missing_checksum_or_archive_identifies_its_path() {
        let scratch = Scratch::empty("missing-candidate").expect("make a release directory");
        let check = || super::check_files(scratch.path(), "0.2.4", "", &mut Vec::new());
        let manifest = "jlreq-0.2.4-crates.sha256";
        for name in [manifest, "jlreq-core-0.2.4.crate"] {
            let error = check().expect_err("missing input");
            assert_eq!(error.kind(), io::ErrorKind::NotFound);
            assert!(error.to_string().contains(name));
            write::file(&scratch.path().join(name), b"").expect("write a candidate file");
        }
    }

    #[test]
    fn only_the_untagged_candidate_matches_its_archive_checksums() {
        let scratch = Scratch::empty("release-crates").expect("make a release directory");
        let dist = scratch.path();
        let contents = b"abc";
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let version = "0.2.4";
        let manifest = dist.join("jlreq-0.2.4-crates.sha256");
        let mut rows = Vec::new();
        for name in ["jlreq", "jlreq-core", "jlreq-conformance"] {
            let archive = format!("{name}-{version}.crate");
            write::file(&dist.join(&archive), contents).expect("write a candidate file");
            rows.push(format!("{digest}  {archive}\n"));
        }
        let check = |text: &str, tags: &str| -> io::Result<bool> {
            write::file(&manifest, text.as_bytes())?;
            let mut findings = Vec::new();
            super::check_files(dist, version, tags, &mut findings)?;
            Ok(findings.is_empty())
        };
        let valid = rows.concat();
        assert!(check(&valid, "").expect("read the candidate"));
        assert!(check(&valid.replace("  ", " *"), "").expect("read the candidate"));
        assert!(!check(&valid, "v0.2.4\n").expect("read the candidate"));
        let first = rows.first().expect("one sample per package");
        for mismatch in [
            valid.replace(first, ""),
            valid.replace(version, "0.2.5"),
            format!("{valid}{first}"),
            valid.replace(digest, &"0".repeat(64)),
        ] {
            assert!(!check(&mismatch, "").expect("read the candidate"));
        }
        write::file(&dist.join("jlreq-0.2.4.crate"), b"changed").expect("write a candidate file");
        assert!(!check(&valid, "").expect("read the candidate"));
    }
}
