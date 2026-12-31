// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Run all cases through the requested milestone in their original suite order.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::{fs, io};

use super::{commands, milestone_entries, milestone_lists};
use crate::conform::{Json, PROTOCOL_CASES_FILE};
use crate::{Gate, process, shared, write};

pub(crate) const GATE: Gate = Gate {
    name: "engine-milestone",
    purpose: "the engine passed the protocol checks and every selected case",
    reference: "docs/design/conformance.md",
    run,
};

fn input(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason.to_owned())
}

fn select(lists: &[String], suite: &str) -> io::Result<String> {
    let mut wanted = BTreeSet::new();
    for list in lists {
        let mut entries = milestone_entries(list).peekable();
        if entries.peek().is_none() {
            return Err(input("a milestone contains no case IDs"));
        }
        for id in entries {
            if !wanted.insert(id) {
                return Err(input(&format!("duplicate milestone case {id}")));
            }
        }
    }
    if wanted.is_empty() {
        return Err(input("the milestone selects no cases"));
    }
    let mut seen = BTreeSet::new();
    let mut selected = String::new();
    for (index, line) in suite.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let number = index
            .checked_add(1)
            .ok_or_else(|| input("line number overflow"))?;
        let record = Json::parse(line)
            .map_err(|error| input(&format!("invalid suite entry at line {number}: {error:?}")))?;
        let id = record
            .get("id")
            .and_then(Json::as_text)
            .filter(|id| !id.trim().is_empty())
            .ok_or_else(|| input(&format!("missing suite ID at line {number}")))?;
        if !seen.insert(id.to_owned()) {
            return Err(input(&format!(
                "duplicate suite case {id} at line {number}"
            )));
        }
        if wanted.remove(id) {
            selected.push_str(line);
            selected.push('\n');
        }
    }
    if let Some(id) = wanted.first() {
        return Err(input(&format!("missing milestone case {id}")));
    }
    Ok(selected)
}

fn completed(report: &str) -> bool {
    report.lines().any(|line| {
        line.strip_prefix("test result: ok. ")
            .and_then(|rest| rest.split_once(" passed;"))
            .is_some_and(|(count, _)| count.parse::<usize>().is_ok_and(|n| n > 0))
    })
}

fn count(number: &str, current: &str) -> io::Result<usize> {
    let value = if number == "current" {
        super::current_milestone(current)
            .filter(|_| milestone_entries(current).all(|s| s.bytes().all(|b| b.is_ascii_digit())))
    } else {
        super::current_milestone(number).filter(|_| number.bytes().all(|b| b.is_ascii_digit()))
    };
    value
        .filter(|n| *n > 0)
        .ok_or_else(|| input("expected a positive milestone number"))
}

fn run(args: &[String]) -> io::Result<Vec<String>> {
    let [name, number] = args else {
        return Err(input("usage: engine-milestone ENGINE NUMBER|current"));
    };
    let manifest = commands::named(name)?;
    let root = shared::workspace_root()?;
    let current = if number == "current" {
        fs::read_to_string(root.join(format!("engines/{name}/milestones/CURRENT")))?
    } else {
        String::new()
    };
    let count = count(number, &current)?;
    let paths = process::tracked_paths(&root, &[])?;
    let lists =
        milestone_lists(&paths, |p| fs::read_to_string(root.join(p)))?.map_err(io::Error::other)?;
    let selected = lists
        .sources
        .get(..count)
        .ok_or_else(|| input("missing milestone"))?;
    let cases = select(
        selected,
        &fs::read_to_string(root.join(PROTOCOL_CASES_FILE))?,
    )?;
    let path = root.join(format!("target/{name}-milestone/suite.ndjson"));
    write::file(&path, cases.as_bytes())?;
    let engine = root.join(manifest.executable);
    let wire = [
        "test",
        "--quiet",
        "-p",
        "jlreq-conformance",
        "--test",
        "builtin_protocol",
        "wire_",
    ]
    .map(OsStr::new);
    let result = process::cargo(&root, &wire, &[("JLREQ_TEST_ENGINE", engine.as_os_str())])?;
    print!("{}", result.stdout_text()?);
    eprint!("{}", result.stderr_text()?);
    if !result.succeeded() || !completed(result.stdout_text()?) {
        return Err(io::Error::other(
            "no engine protocol tests passed or a test failed",
        ));
    }
    let mut runner = ["run", "--quiet", "-p", "jlreq-conformance", "--", "run"]
        .map(OsStr::new)
        .to_vec();
    runner.extend([engine.as_os_str(), path.as_os_str()]);
    if process::cargo_shown_without(&root, &runner, &[])? != Some(0) {
        return Err(io::Error::other("engine suite failed"));
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::{completed, count, select};

    #[test]
    fn accept_positive_milestones_and_the_manifest_selection() {
        assert_eq!(
            count("current", "3 # approved\n").expect("positive milestone"),
            3
        );
        assert_eq!(count("1", "3").expect("positive milestone"), 1);
        assert_eq!(count("01", "").expect("positive milestone"), 1);
        for invalid in ["", "0", "+1", "-1", "1 2", "1\n2", "1#"] {
            assert!(
                count(invalid, "3")
                    .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidInput)
            );
        }
        for invalid in ["", "0", "+1", "1\n2", "-1"] {
            assert!(
                count("current", invalid)
                    .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidInput)
            );
        }
    }

    #[test]
    fn require_a_protocol_test_to_pass() {
        assert!(completed(
            "running 203 tests\n...\ntest result: ok. 203 passed; 0 failed; 1 ignored;"
        ));
        assert!(!completed(
            "test result: ok. 0 passed; 0 failed; 1 ignored;"
        ));
        assert!(!completed("test result: FAILED. 1 passed; 1 failed;"));
        assert!(!completed("test result: ok. 1 filtered out;"));
        assert!(!completed(""));
    }

    #[test]
    fn identify_the_invalid_line_in_the_complete_suite() {
        let source = "\n{\"id\":\"first\"}\n{";
        let error = select(&["first".into()], source).expect_err("malformed JSON");
        assert!(
            error
                .to_string()
                .starts_with("invalid suite entry at line 3:")
        );
    }

    #[test]
    fn report_which_record_is_missing_a_text_identifier() {
        for invalid in [
            r#"{"id":23}"#,
            r#"{"id":""}"#,
            r#"{"nested":{"id":"first"}}"#,
        ] {
            let suite = format!("{{\"id\":\"first\"}}\n{invalid}");
            let error = select(&["first".into()], &suite).expect_err("missing text ID");
            assert_eq!(error.to_string(), "missing suite ID at line 2");
        }
    }

    #[test]
    fn report_the_second_occurrence_of_a_repeated_identifier() {
        let record = r#"{"id":"first"}"#;
        let suite = format!("{record}\n\n{record}");
        let error = select(&["first".into()], &suite).expect_err("duplicate");
        assert_eq!(error.to_string(), "duplicate suite case first at line 3");
    }

    #[test]
    fn milestones_match_top_level_ids_once_in_suite_order() {
        let first = r#"{"nested":{"id":"middle"},"id":"first"}"#;
        let second = r#"{"id":"middle"}"#;
        let third = r#"{"id":"last"}"#;
        let source = format!("{first}\n{second}\n{third}\n");
        let lists = ["last # comment", "  first\n"].map(str::to_owned);
        assert_eq!(
            select(&lists, &source).expect("two milestones"),
            format!("{first}\n{third}\n")
        );
        assert!(
            select(&lists, &format!("{source}{first}\n"))
                .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidInput)
        );
        assert!(
            select(&["first".into(), " first".into()], &source)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidInput)
        );
        assert!(
            select(&["last".into(), "# empty".into()], &source)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidInput)
        );
        assert!(
            select(&["middle".into()], first)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidInput)
        );
        assert!(
            select(&lists, r#"{"id":3}"#)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidInput)
        );
        assert!(
            select(&lists, "{")
                .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidInput)
        );
    }
}
