// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Publish the titles and status of the tracked architecture decisions.

use std::collections::{BTreeMap, BTreeSet};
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

fn successor(name: &str, body: &str) -> io::Result<String> {
    let mut candidates = super::matching_local_links(body, |context| {
        let Some((prefix, suffix)) = context else {
            return false;
        };
        (suffix.starts_with(" superseded ") && !suffix.starts_with(" superseded by "))
            || prefix.rsplit_once('[').is_some_and(|(before, label)| {
                !label.is_empty()
                    && before
                        .trim_end()
                        .to_ascii_lowercase()
                        .ends_with("superseded by")
            })
    })
    .into_iter();
    let Some(link) = candidates.next() else {
        return Err(invalid(name, "missing link to the successor"));
    };
    if candidates.next().is_some() {
        return Err(invalid(name, "ambiguous successor"));
    }
    Ok(link.target)
}

fn check_links(
    records: &BTreeMap<String, String>,
    links: &BTreeMap<&str, String>,
) -> io::Result<()> {
    for &name in links.keys() {
        let mut seen = BTreeSet::new();
        let mut current = name;
        while let Some(target) = links.get(current) {
            if !seen.insert(current) {
                return Err(invalid(name, "cycle in the links to successors"));
            }
            if !records.contains_key(target) {
                return Err(invalid(name, "unknown successor"));
            }
            current = target;
        }
    }
    Ok(())
}

fn render(records: &BTreeMap<String, String>) -> io::Result<String> {
    if records.is_empty() {
        return Err(io::Error::other("no architecture decisions found"));
    }
    let mut sections = BTreeMap::<&str, String>::new();
    let mut successors = BTreeMap::new();
    for (name, text) in records {
        let (metadata, body) = text
            .strip_prefix("---\n")
            .and_then(|s| s.split_once("\n---\n"))
            .ok_or_else(|| invalid(name, "missing front matter"))?;
        let field = |key: &str| {
            let mut values = metadata
                .lines()
                .filter_map(|line| line.strip_prefix(key))
                .map(str::trim);
            let value = values.next();
            if values.next().is_some() {
                return Err(invalid(name, &format!("duplicate {key} field")));
            }
            Ok(value)
        };
        let status = field("status:")?.ok_or_else(|| invalid(name, "missing status"))?;
        if !HEADINGS.iter().any(|(key, _)| *key == status) {
            return Err(invalid(name, "unknown status"));
        }
        let note = if status == "superseded" {
            let target = successor(name, body)?;
            let link = format!(" · [Successor]({target})");
            successors.insert(name.as_str(), target);
            link
        } else {
            String::new()
        };
        let title = body
            .lines()
            .find_map(|line| line.strip_prefix("# "))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid(name, "missing title"))?;
        let date = field("date:")?;
        if date.is_some_and(|s| !crate::release::valid_date(s)) {
            return Err(invalid(name, "invalid date"));
        }
        let label = date.unwrap_or("date unrecorded");
        writeln!(
            sections.entry(status).or_default(),
            "\n[{title}]({name}) · {label}{note}."
        )
        .map_err(io::Error::other)?;
    }
    check_links(records, &successors)?;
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
    let write = arguments == ["--write-architecture-index"];
    if !write && arguments != ["--check-architecture-index"] {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected --check-architecture-index, --write-architecture-index or --write-trace-support",
        ));
    }
    let mut inputs = Vec::new();
    let mut records = BTreeMap::new();
    let dir = root.join("docs/adr");
    for path in files.iter().filter(|p| p.parent() == Some(dir.as_path())) {
        let name = crate::shared::repository_path(path, &dir)?;
        if name != "README.md" && path.extension().is_some_and(|extension| extension == "md") {
            inputs.push(path.as_path());
            records.insert(name, fs::read_to_string(path)?);
        }
    }
    let expected = render(&records)?;
    let index = root.join(INDEX);
    match fs::symlink_metadata(&index) {
        Ok(metadata) if !metadata.is_file() => {
            return Err(io::Error::other(format!("{INDEX} must be a regular file")));
        },
        Ok(_) if fs::read(&index)? == expected.as_bytes() => return Ok(Vec::new()),
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {},
    }
    if write {
        crate::write::replace(&index, &inputs, |pending| {
            crate::write::file(pending, expected.as_bytes())
        })?;
        return Ok(Vec::new());
    }
    Ok(vec![format!(
        "{INDEX} differs from the records. Run `just generate`."
    )])
}

#[cfg(test)]
mod tests {
    use super::render;
    use std::collections::BTreeMap;

    #[test]
    fn a_superseded_decision_links_to_a_successor_in_the_index() {
        let record = |ending: &str| format!("---\nstatus: superseded\n---\n# Earlier\n{ending}\n");
        let successor = "---\nstatus: accepted\ndate: 2026-01-02\n---\n# Current\n";
        let link = "[Current](current.md) superseded the earlier choice.";
        let index = |before, after: &str| {
            render(&BTreeMap::from([
                ("before.md".to_owned(), record(before)),
                ("current.md".to_owned(), after.to_owned()),
            ]))
        };
        let result = index(link, successor).expect("both records");
        assert!(result.contains("## Accepted\n\n[Current](current.md) · 2026-01-02."));
        assert!(result.contains(
            "## Superseded\n\n[Earlier](before.md) · date unrecorded · [Successor](current.md)."
        ));
        for ending in [
            "",
            "See [Current](current.md) for another choice.",
            "[Unknown](missing.md) superseded the earlier choice.",
            "[Self](before.md) superseded the earlier choice.",
            "~~~md\n[Current](current.md) superseded the earlier choice.\n~~~",
        ] {
            index(ending, successor).expect_err("missing or invalid successor");
        }
        let cycle = record("[Earlier](before.md) superseded the current choice.");
        index(link, &cycle).expect_err("a cycle");
    }

    #[test]
    fn malformed_metadata_cannot_hide_or_reclassify_a_record() {
        render(&BTreeMap::new()).expect_err("no decisions");
        for source in [
            "---\nstatus: proposed\nstatus: accepted\n---\n# Choice\n",
            "---\nstatus: accepted\ndate: 2026-02-01\ndate: 2026-12-31\n---\n# Choice\n",
            "---\nstatus: proposed\ndate: 2026-02-29\n---\n# Choice\n",
            "---\nstatus: unknown\n---\n# Choice\n",
            "---\nstatus: accepted\n---\n## Decision\n",
            "---\ndate: 2026-01-02\n---\n# Choice\nstatus: accepted\n",
            "# Choice\nstatus: proposed\n",
        ] {
            let records = BTreeMap::from([("choice.md".to_owned(), source.to_owned())]);
            let result = render(&records);
            assert!(result.is_err());
            let error = result.expect_err("malformed decision");
            assert!(error.to_string().contains("docs/adr/choice.md"));
        }
    }

    #[test]
    fn generation_repairs_only_the_index_and_excludes_the_index_itself() {
        let record = "docs/adr/use-lines.md";
        let body = "---\nstatus: proposed\n---\n\n# Use lines\n";
        let scratch = crate::write::Scratch::new(
            "decision-index",
            &[
                (record, body),
                (super::INDEX, "stale"),
                ("docs/other.md", "Outside the index."),
            ],
        )
        .expect("the tracked documents");
        let root = scratch.path();
        let paths = [record, super::INDEX, "docs/other.md"].map(|file| root.join(file));
        let execute = |flag: &str| super::run(root, &paths, &[flag.to_owned()]);
        let read = |path: &str| std::fs::read_to_string(root.join(path)).expect("the file");
        let check = || execute("--check-architecture-index").expect("check the index");
        assert_eq!(check().len(), 1);
        assert_eq!(read(super::INDEX), "stale");
        let write = || {
            let result = execute("--write-architecture-index");
            assert!(result.is_ok());
            result.expect("generate the index")
        };
        assert_eq!(write(), Vec::<String>::new());
        assert_eq!(check(), Vec::<String>::new());
        assert_eq!(
            read(super::INDEX),
            "# Architecture decisions\n\n## Proposed\n\n[Use lines](use-lines.md) · date unrecorded.\n"
        );
        assert_eq!(write(), Vec::<String>::new());
        assert_eq!(read(record), body);
        assert_eq!(read("docs/other.md"), "Outside the index.");
        execute("--write").expect_err("unknown argument");
    }

    #[test]
    fn a_reference_beside_the_successor_does_not_replace_the_decision() {
        let chosen = "Superseded by [Current](current.md) after [a review](review.md).";
        let related = "See [review](review.md) and [Current](current.md) for the record.";
        let result = super::successor("earlier.md", chosen);
        assert!(result.is_ok());
        assert_eq!(result.expect("one successor"), "current.md");
        super::successor("earlier.md", related).expect_err("no successor");
        let ambiguous = "Superseded by [A](a.md).\nSuperseded by [B](b.md).";
        super::successor("earlier.md", ambiguous).expect_err("two successors");
    }

    #[test]
    fn the_index_reads_the_same_markdown_extensions_as_the_repository() {
        let record = "docs/adr/use-lines.md";
        let dotfile = "docs/adr/.md";
        let body = "---\nstatus: accepted\n---\n# Use lines\n";
        let scratch = crate::write::Scratch::new(
            "decision-documents",
            &[(record, body), (dotfile, "No extension.\n")],
        )
        .expect("the tracked files");
        let root = scratch.path();
        let paths = [record, dotfile].map(|name| root.join(name));
        let result = super::run(root, &paths, &["--check-architecture-index".to_owned()]);
        assert!(result.is_ok());
        assert_eq!(result.expect("the index is missing").len(), 1);
    }

    #[test]
    fn a_repeated_target_keeps_the_context_of_each_link() {
        for line in [
            "Superseded by [Current](current.md) with [details](current.md).",
            "See [details](current.md). Superseded by [Current](current.md).",
            "See [details](current.md). [Current](current.md) superseded the split.",
            "[Earlier](earlier.md) superseded by [Current](current.md).",
        ] {
            let result = super::successor("earlier.md", line);
            assert!(result.is_ok());
            assert_eq!(result.expect("one successor"), "current.md");
        }
        let two = "Superseded by [A](a.md). Superseded by [B](b.md).";
        super::successor("earlier.md", two).expect_err("two successors");
    }
}
