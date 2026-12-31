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
            format!("{date} is not a valid calendar date in YYYY-MM-DD format"),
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
    let references = format!(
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
            notes.push_str(&references);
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

#[cfg(test)]
mod tests {

    #[test]
    fn the_notes_keep_every_entry_and_reject_a_second_finalization() {
        let source = "# Changes\n\n## [Unreleased]\n\n- First entry.\n- Second entry.\n\n[Unreleased]: replace\n";
        let date = "2028-02-29";
        let version = "0.2.4";
        let release = |text: &str| super::prepare(text, version, date);
        let repository = env!("CARGO_PKG_REPOSITORY");
        let result = release(source).expect("prepare a release");
        let expected = format!(
            "# Changes\n\n## [Unreleased]\n\nNothing yet.\n\n## [0.2.4] - {date}\n\n- First entry.\n- Second entry.\n\n[Unreleased]: {repository}/compare/v0.2.4...HEAD\n[0.2.4]: {repository}/releases/tag/v0.2.4\n"
        );
        assert_eq!(result, expected);
        release(&result).expect_err("reject invalid input");
        assert_eq!(
            release(&source.replace("]\n\n-", "]\n-")).expect("prepare adjacent entries"),
            expected
        );
        for malformed in [
            source.replace("## [Unreleased]", ""),
            source.replace("[Unreleased]: replace", ""),
            format!("{source}\n## [Unreleased]"),
            format!("{source}\n[Unreleased]: copy"),
            format!("{source}\n[0.2.4]: link"),
            format!("{source}\n## [0.2.4]"),
        ] {
            release(&malformed).expect_err("reject invalid input");
        }
    }
}
