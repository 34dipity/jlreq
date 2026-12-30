// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The comments gate's lexers, each read against its own language's fixtures, and the gate run over this tree.
//!
//! Every language has two fixtures under `tests/comments/`, and both open with the SPDX header in that language's form.
//! Each is a text file named for the source it holds, `accepted.rs.txt`, so that neither the gate nor any other tool reads it as a source of the tree: the fixtures are the one place in the tree that holds refused comments on purpose.
//! `accepted` holds only what the policy keeps, beside comment markers hidden inside every kind of literal, and the gate refuses none of its lines.
//! `refused` holds every kind of comment the policy refuses, each on a line that says `REFUSED`, beside the same evasions, and the gate refuses exactly the lines that say it.

mod check_support;

use check_support::{ensure, ensure_eq};

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;

use xtask::comments::{Language, read};

/// The word every line a `refused` fixture expects to be refused carries.
const MARK: &str = "REFUSED";

/// Each language and the extension of its fixtures.
const FIXTURES: [(Language, &str); 6] = [
    (Language::Rust, "rs"),
    (Language::OCaml, "ml"),
    (Language::Racket, "rkt"),
    (Language::Haskell, "hs"),
    (Language::Lean, "lean"),
    (Language::Shell, "sh"),
];

/// The fixture `kind` of `language`, by the name of the source it holds and its text.
fn fixture(language: Language, extension: &str, kind: &str) -> io::Result<(String, String)> {
    let relative = format!("{name}/{kind}.{extension}", name = language.name());
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("comments")
        .join(format!("{relative}.txt"));
    Ok((relative, fs::read_to_string(path)?))
}

#[test]
fn an_accepted_fixture_opens_with_its_header_and_has_no_line_refused() -> Result<(), Box<dyn Error>>
{
    for (language, extension) in FIXTURES {
        let (path, source) = fixture(language, extension, "accepted")?;
        ensure_eq!(Language::of(&path), Some(language), "{path}");
        let reading = read(language, &source).map_err(|error| format!("{path}: {error}"))?;
        ensure!(reading.header, "{path} opens with its header");
        ensure!(reading.refused.is_empty(), "{path}: {:?}", reading.refused);
        ensure!(!source.contains(MARK), "{path} marks nothing");
    }
    Ok(())
}

#[test]
fn a_refused_fixture_has_exactly_its_marked_lines_refused() -> Result<(), Box<dyn Error>> {
    for (language, extension) in FIXTURES {
        let (path, source) = fixture(language, extension, "refused")?;
        let reading = read(language, &source).map_err(|error| format!("{path}: {error}"))?;
        ensure!(reading.header, "{path} opens with its header");
        let marked: BTreeSet<usize> = (1_usize..)
            .zip(source.lines())
            .filter(|(_, line)| line.contains(MARK))
            .map(|(line, _)| line)
            .collect();
        let refused: BTreeSet<usize> = reading.refused.iter().copied().collect();
        ensure!(marked.len() > 5, "{path} marks its refused lines");
        ensure_eq!(
            refused,
            marked,
            "{path}: refused on the left, marked on the right"
        );
    }
    Ok(())
}

#[test]
fn a_fixture_without_its_header_counts_the_header_lines_it_has() -> Result<(), Box<dyn Error>> {
    for (language, extension) in FIXTURES {
        let (path, source) = fixture(language, extension, "accepted")?;
        let lines: Vec<&str> = source.lines().collect();
        let (first, second) = if matches!(language, Language::Racket | Language::Shell) {
            (2_usize, 3_usize)
        } else {
            (1_usize, 2_usize)
        };
        let mut without_license = lines.clone();
        without_license.remove(second);
        let two_lines = without_license.join("\n");
        let reading = read(language, &two_lines).map_err(|error| format!("{path}: {error}"))?;
        ensure!(!reading.header, "{path} without its license line");
        ensure_eq!(
            reading.refused,
            [first, second],
            "{path}: the two header lines left count"
        );
    }
    Ok(())
}

#[test]
fn the_comments_gate_holds_over_this_tree() -> io::Result<()> {
    let gate = xtask::gate("comments").ok_or_else(|| io::Error::other("no comments gate"))?;
    let violations = (gate.run)(&[])?;
    ensure!(violations.is_empty(), "{violations:#?}");
    Ok(())
}

#[test]
fn the_comments_gate_takes_no_arguments() {
    let gate = xtask::gate("comments").expect("the comments gate");
    for option in ["--frobnicate", "--bless"] {
        let refused = (gate.run)(&[String::from(option)]);
        assert!(refused.is_err_and(|error| error.kind() == io::ErrorKind::InvalidInput));
    }
}

#[test]
fn the_comment_summary_reports_sources_without_a_ceiling() {
    let scan = xtask::command(std::ffi::OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
        .arg("comments")
        .output()
        .expect("comments");
    let report = std::str::from_utf8(&scan.stdout).expect("UTF-8 report");
    assert!(scan.status.success(), "{report}");
    assert!(!report.contains("ceiling"));
    for language in ["rust", "ocaml", "racket", "haskell", "lean", "shell"] {
        assert!(report.contains(language), "{report}");
    }
}
