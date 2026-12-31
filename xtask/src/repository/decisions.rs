// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Publish the titles and status of the tracked architecture decisions.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const INDEX: &str = "docs/adr/README.md";
const HEADINGS: [(&str, &str); 3] = [
    ("accepted", "Accepted"),
    ("proposed", "Proposed"),
    ("superseded", "Superseded"),
];

fn invalid(name: &str, cause: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("docs/adr/{name}: {cause}"),
    )
}

fn render(records: &BTreeMap<String, String>) -> io::Result<String> {
    if records.is_empty() {
        return Err(io::Error::other("no architecture decisions found"));
    }
    let mut sections = BTreeMap::<&str, String>::new();
    for (name, text) in records {
        let (metadata, body) = text
            .strip_prefix("---\n")
            .and_then(|s| s.split_once("\n---\n"))
            .ok_or_else(|| invalid(name, "missing front matter"))?;
        let field = |key: &str| {
            metadata
                .lines()
                .find_map(|line| line.strip_prefix(key))
                .map(str::trim)
        };
        let status = field("status:").ok_or_else(|| invalid(name, "missing status"))?;
        if !HEADINGS.iter().any(|(key, _)| *key == status) {
            return Err(invalid(name, "unknown status"));
        }
        let title = body
            .lines()
            .find_map(|line| line.strip_prefix("# "))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid(name, "missing title"))?;
        let date = field("date:");
        if date.is_some_and(|s| !crate::release::valid_date(s)) {
            return Err(invalid(name, "invalid date"));
        }
        let label = date.unwrap_or("date unrecorded");
        writeln!(
            sections.entry(status).or_default(),
            "\n[{title}]({name}) · {label}."
        )
        .map_err(io::Error::other)?;
    }
    let mut contents = String::from("# Architecture decisions\n");
    for (status, heading) in HEADINGS {
        if let Some(entries) = sections.get(status) {
            contents.push_str("\n## ");
            contents.push_str(heading);
            contents.push('\n');
            contents.push_str(entries);
        }
    }
    Ok(contents)
}

pub(super) fn run(root: &Path, files: &[PathBuf], arguments: &[String]) -> io::Result<Vec<String>> {
    if arguments != ["--check-architecture-index"] {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut records = BTreeMap::new();
    let dir = root.join("docs/adr");
    for path in files.iter().filter(|p| p.parent() == Some(dir.as_path())) {
        let name = crate::shared::repository_path(path, &dir)?;
        if name != "README.md" && name.ends_with(".md") {
            records.insert(name, fs::read_to_string(path)?);
        }
    }
    let expected = render(&records)?;
    match fs::read_to_string(root.join(INDEX)) {
        Ok(actual) if actual == expected => Ok(Vec::new()),
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(vec![format!(
            "{INDEX} differs from the records. Run `just generate`."
        )]),
    }
}
