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
        for id in milestone_entries(list) {
            if !wanted.insert(id) {
                return Err(input(&format!("duplicate milestone case {id}")));
            }
        }
    }
    if wanted.is_empty() {
        return Err(input("the milestone selects no cases"));
    }
    let mut selected = String::new();
    for line in suite.lines().filter(|line| !line.trim().is_empty()) {
        let record = Json::parse(line).map_err(|_| input("invalid suite entry"))?;
        let id = record
            .get("id")
            .and_then(Json::as_text)
            .ok_or_else(|| input("missing suite ID"))?;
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

fn run(args: &[String]) -> io::Result<Vec<String>> {
    let [name, number] = args else {
        return Err(input("usage: engine-milestone ENGINE NUMBER"));
    };
    let count = number
        .parse::<usize>()
        .map_err(|_| input("expected a milestone number"))?;
    let manifest = commands::named(name)?;
    let root = shared::workspace_root()?;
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
    if !result.succeeded() {
        return Err(io::Error::other("engine protocol tests failed"));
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
