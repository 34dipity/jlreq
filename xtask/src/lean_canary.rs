// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Require one audit rejection for each intentional error in the proof canary.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use crate::{Gate, command, shared, write};

pub(crate) const GATE: Gate = Gate {
    name: "lean-selftest",
    purpose: "the audit rejected each canary theorem for its intended reason",
    reference: "proofs/lean/README.md",
    run,
};

const UNFINISHED: &str = "Canary.unfinished: sorryAx (an unfinished proof)";
const HYPOTHETICAL: &str =
    "Canary.hypothetical: a hypothesis inside its conclusion (no witness shows it can hold)";

fn compiled(reason: &str) -> bool {
    reason
        .strip_prefix("Canary.compiled: Canary.compiled._native.native_decide")
        .is_some_and(|suffix| suffix.ends_with(" (trust in compiled code)"))
}

fn rejected(code: Option<i32>, errors: &str) -> bool {
    let reasons = errors
        .lines()
        .filter_map(|line| line.strip_prefix("jlreq-audit: REJECT "))
        .collect::<Vec<_>>();
    code == Some(1)
        && reasons.len() == 3
        && reasons.contains(&UNFINISHED)
        && reasons.contains(&HYPOTHETICAL)
        && reasons.into_iter().any(compiled)
}

fn require_module(path: &Path) -> io::Result<()> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    if metadata.is_file() && metadata.len() > 0 {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!("expected a nonempty module at {}", path.display()),
    ))
}

fn build(directory: &Path, target: &str) -> io::Result<()> {
    let status = command(OsStr::new("lake"), &["build", target].map(OsStr::new))
        .current_dir(directory)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "lake build {target} failed with {status}"
        )));
    }
    Ok(())
}

fn run(args: &[String]) -> io::Result<Vec<String>> {
    if !args.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "lean-selftest takes no arguments",
        ));
    }
    let root = shared::workspace_root()?;
    let canary = root.join("proofs/lean-canary");
    let proofs = root.join("proofs/lean");
    let output = root.join("target/lean-canary");
    let imports = output.join("lib/lean");
    require_module(&canary.join("Canary.lean"))?;
    build(&canary, "Canary")?;
    require_module(&imports.join("Canary.olean"))?;
    build(&proofs, "jlreq-audit")?;
    let result = command(
        OsStr::new("lake"),
        &["exe", "jlreq-audit", "Canary"].map(OsStr::new),
    )
    .current_dir(&proofs)
    .env("LEAN_PATH", imports)
    .output()?;
    write::file(&output.join("audit.tsv"), &result.stdout)?;
    write::file(&output.join("audit.err"), &result.stderr)?;
    let errors = String::from_utf8(result.stderr).map_err(io::Error::other)?;
    eprint!("{errors}");
    if !rejected(result.status.code(), &errors) {
        return Err(io::Error::other(format!(
            "expected three canary rejections and exit code 1, got {}",
            result.status
        )));
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::{rejected, require_module};

    #[test]
    fn reject_missing_empty_and_non_file_modules() {
        let files =
            crate::write::Scratch::new("lean-modules", &[("empty", ""), ("present", "module")])
                .expect("proof modules");
        let root = files.path();
        let absent = require_module(&root.join("absent")).expect_err("absent");
        assert_eq!(absent.kind(), std::io::ErrorKind::NotFound);
        for path in [root.to_owned(), root.join("empty")] {
            let error = require_module(&path).expect_err("invalid file");
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        }
        require_module(&root.join("present")).expect("nonempty module");
    }

    #[test]
    fn require_every_reason_and_the_rejection_exit_status() {
        let errors = "building audit\n\
            jlreq-audit: REJECT Canary.unfinished: sorryAx (an unfinished proof)\n\
            jlreq-audit: REJECT Canary.compiled: Canary.compiled._native.native_decide_1 (trust in compiled code)\n\
            jlreq-audit: REJECT Canary.hypothetical: a hypothesis inside its conclusion (no witness shows it can hold)\n";
        assert!(rejected(Some(1), errors));
        for code in [None, Some(0), Some(2), Some(101)] {
            assert!(!rejected(code, errors));
        }
        assert!(!rejected(Some(1), ""));
        for needle in [
            "sorryAx",
            "compiled._native",
            "native_decide",
            "compiled code",
            "no witness",
            "Canary.hypothetical",
        ] {
            assert!(!rejected(Some(1), &errors.replace(needle, "unexpected")));
        }
        assert!(!rejected(
            Some(1),
            &format!("{errors}jlreq-audit: REJECT unrelated\n")
        ));
        assert!(!rejected(Some(1), &errors.replace("REJECT", "ACCEPT")));
    }
}
