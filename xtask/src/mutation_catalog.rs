// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Require the selected package to contribute candidates to a full mutation run.

use std::{fs, io};

use crate::{Gate, conform::Json};

pub(crate) const GATE: Gate = Gate {
    name: "mutation-catalog",
    purpose: "the catalog contains mutation candidates for the selected package",
    reference: "CONTRIBUTING.md#mutation-testing",
    run,
};

fn count(package: &str, catalog: &Json) -> Result<usize, &'static str> {
    if catalog.get("document_type").and_then(Json::as_text) != Some("rust-mutants/catalog")
        || catalog.get("schema_version").and_then(Json::as_integer) != Some(1)
    {
        return Err("unknown catalog format");
    }
    let selection = catalog
        .get("selection")
        .and_then(|entry| entry.get("packages"))
        .and_then(Json::as_array);
    if !matches!(selection, Some([name]) if name.as_text() == Some(package)) {
        return Err("unexpected package selection");
    }
    let candidates = catalog
        .get("mutants")
        .and_then(Json::as_array)
        .filter(|items| !items.is_empty())
        .ok_or("no candidates")?;
    if candidates
        .iter()
        .any(|entry| entry.get("package").and_then(Json::as_text) != Some(package))
    {
        return Err("unexpected candidate package");
    }
    Ok(candidates.len())
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let [package, path] = arguments else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: mutation-catalog PACKAGE CATALOG",
        ));
    };
    let contents = fs::read_to_string(path)
        .map_err(|error| io::Error::new(error.kind(), format!("{path}: {error}")))?;
    let catalog = Json::parse(&contents).map_err(|error| {
        io::Error::new(io::ErrorKind::InvalidData, format!("{path}: {error:?}"))
    })?;
    match count(package, &catalog) {
        Ok(found) => {
            println!("{package}: {found} mutation candidates");
            Ok(Vec::new())
        },
        Err(problem) => Ok(vec![format!("{path}: {problem} for {package}")]),
    }
}
