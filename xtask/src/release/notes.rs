// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Prepare the change log without touching the publication or tag.

use crate::{Gate, shared, write};
use std::{fs, io};

pub(crate) const GATE: Gate = Gate {
    name: "release-notes",
    purpose: "the change log names the candidate and its release date",
    reference: "docs/RELEASING.md",
    run,
};

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let [date] = arguments else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected one release date",
        ));
    };
    if !super::valid_date(date) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a calendar date in YYYY-MM-DD format",
        ));
    }
    let path = shared::workspace_root()?.join("CHANGELOG.md");
    let source = fs::read_to_string(&path)?;
    let result = prepare(&source, super::VERSION, date)?;
    write::replace(&path, &[], |tmp| write::file(tmp, result.as_bytes()))?;
    Ok(Vec::new())
}

fn prepare(source: &str, version: &str, date: &str) -> io::Result<String> {
    const HEADING: &str = "## [Unreleased]";
    const LINK: &str = "[Unreleased]:";
    const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
    let tag = format!("v{version}");
    if source.contains(&format!("## [{version}]")) || source.contains(&format!("[{version}]:")) {
        return Err(io::Error::other(format!(
            "CHANGELOG.md already lists {version}"
        )));
    }
    let title = format!("{HEADING}\n\nNothing yet.\n\n## [{version}] - {date}\n");
    let links = format!(
        "{LINK} {REPOSITORY}/compare/{tag}...HEAD\n[{version}]: {REPOSITORY}/releases/tag/{tag}"
    );
    let mut lines = source.lines().peekable();
    let mut heading = false;
    let mut link = false;
    let mut notes = String::new();
    while let Some(line) = lines.next() {
        if line == HEADING {
            if heading {
                return Err(io::Error::other("duplicate Unreleased heading"));
            }
            heading = true;
            notes.push_str(&title);
            lines.next_if_eq(&"");
        } else if line.starts_with(LINK) {
            if !heading || link {
                return Err(io::Error::other("duplicate or misplaced Unreleased link"));
            }
            link = true;
            notes.push_str(&links);
        } else {
            notes.push_str(line);
        }
        notes.push('\n');
    }
    if !link {
        return Err(io::Error::other("expected the Unreleased heading and link"));
    }
    Ok(notes)
}
