// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pass the guard selected by a native compiler through the audited stream theorem.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use crate::{process, write};

const SOURCE: &str = include_str!("../../proofs/lean/Jlreq/Wire.lean");

#[derive(Clone, Copy)]
pub(crate) enum Outcome {
    Accepted,
    Counterexample,
}

fn invalid(problem: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, problem.into())
}

fn expression(output: &str) -> io::Result<String> {
    let row = output
        .strip_suffix('\n')
        .ok_or_else(|| invalid("incomplete reader program"))?;
    let mut fields = row.split('\t');
    if fields.next() != Some("all-chars") {
        return Err(invalid("unsupported reader operation"));
    }
    let alphabet = fields
        .map(|s| {
            let number = s.parse::<u32>().map_err(|err| invalid(err.to_string()))?;
            if char::from_u32(number).is_none() || number.to_string() != s {
                return Err(invalid("invalid character in reader program"));
            }
            Ok(format!("Char.ofNat {number}"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    if alphabet.is_empty() {
        return Err(invalid("empty character test"));
    }
    Ok(format!("  chars.all [{}].contains", alphabet.join(", ")))
}

fn theorem_error(program: &str, report: &str) -> bool {
    program
        .lines()
        .zip(1..)
        .skip_while(|(line, _)| !line.starts_with("theorem haskell_blank "))
        .take_while(|(line, _)| !line.is_empty())
        .any(|(_, number)| {
            let prefix = format!("Wire.lean:{number}:");
            report
                .lines()
                .any(|line| line.starts_with(&prefix) && line.contains(": error:"))
        })
}

/// Replace only the expression under the original theorem and keep its statement and proof intact.
pub(crate) fn check(directory: &Path, output: &str, outcome: Outcome) -> io::Result<()> {
    let header = "def haskellBlank (chars : List Char) : Bool :=\n";
    let (_, tail) = SOURCE
        .split_once(header)
        .ok_or_else(|| invalid("missing reader definition"))?;
    let (original, _) = tail
        .split_once('\n')
        .ok_or_else(|| invalid("missing reader expression"))?;
    let term = expression(output)?;
    let source = SOURCE.replacen(
        &format!("{header}{original}"),
        &format!("{header}{term}"),
        1,
    );
    if (SOURCE == source) != matches!(outcome, Outcome::Accepted) {
        return Err(invalid("native expression and model disagree"));
    }
    write::file(&directory.join("Wire.lean"), source.as_bytes())?;
    let arguments = [
        "env",
        "lean",
        "-DautoImplicit=false",
        "-DrelaxedAutoImplicit=false",
        "-DwarningAsError=true",
        "Wire.lean",
    ]
    .map(OsStr::new);
    let checked = process::verifier(
        directory,
        OsStr::new("lake"),
        &arguments,
        &[
            "LEAN_PATH",
            "LEAN_SRC_PATH",
            "LAKE_PACKAGES_DIR",
            "ELAN_TOOLCHAIN",
        ],
    )?;
    let report = checked.stdout_text()?;
    let expected = match outcome {
        Outcome::Accepted => checked.succeeded() && report.is_empty(),
        Outcome::Counterexample => {
            checked.code == Some(1) && theorem_error(&source, report) && report.contains("is false")
        },
    };
    if !expected || !checked.stderr.is_empty() {
        return Err(invalid(format!(
            "reader proof failed: {report}{}",
            checked.stderr_text()?
        )));
    }
    Ok(())
}
