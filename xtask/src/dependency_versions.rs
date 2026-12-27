// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the direct dependency ranges a consumer inherits.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::path::Path;

use crate::conform::Json;
use crate::process;
use crate::shared::{Gate, workspace_root};

pub(crate) const GATE: Gate = Gate {
    name: "dependency-versions",
    purpose: "the text dependencies support compatible versions and their declared lower bounds",
    reference: "docs/adr/support-compatible-dependencies-and-check-unicode-data-by-operation.md",
    run,
};

const DIRECT: [&str; 5] = [
    "harfrust",
    "icu_segmenter",
    "sha2",
    "unicode-bidi",
    "fontique",
];

type Versions<'a> = BTreeMap<&'static str, &'a str>;

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if !arguments.is_empty() && arguments != ["--requirements"] {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: dependency-versions [--requirements]",
        ));
    }
    let metadata = workspace_metadata(&workspace_root()?)?;
    let versions = lower_bounds(&metadata)?;
    println!("dependency-versions: {versions:?}");
    Ok(Vec::new())
}

fn workspace_metadata(root: &Path) -> io::Result<Json> {
    let output = process::cargo(
        root,
        &[
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--locked",
            "--offline",
        ]
        .map(OsStr::new),
        &[],
    )?;
    if !output.succeeded() {
        return Err(io::Error::other(output.stderr_text()?.to_owned()));
    }
    Json::parse(output.stdout_text()?)
        .map_err(|error| io::Error::other(format!("invalid Cargo metadata: {error:?}")))
}

fn requirement<'a>(metadata: &'a Json, package: &str, name: &str) -> io::Result<&'a str> {
    let mut entries = metadata
        .get("packages")
        .and_then(Json::as_array)
        .unwrap_or_default()
        .iter()
        .filter(|item| item.get("name").and_then(Json::as_text) == Some(package))
        .filter_map(|item| item.get("dependencies").and_then(Json::as_array))
        .flatten()
        .filter(|dep| dep.get("name").and_then(Json::as_text) == Some(name));
    let (Some(entry), None) = (entries.next(), entries.next()) else {
        return Err(io::Error::other(format!(
            "expected one {name} dependency in {package}"
        )));
    };
    entry
        .get("req")
        .and_then(Json::as_text)
        .and_then(|req| req.strip_prefix('^'))
        .ok_or_else(|| io::Error::other(format!("{package} must use a compatible {name} range")))
}

fn lower_bounds(metadata: &Json) -> io::Result<Versions<'_>> {
    let mut versions = Versions::new();
    for name in DIRECT {
        let version = requirement(metadata, "jlreq", name)?;
        versions.insert(name, version);
    }
    for (package, name) in [
        ("jlreq-conformance", "harfrust"),
        ("jlreq-conformance", "icu_segmenter"),
        ("jlreq-conformance", "sha2"),
        ("xtask", "sha2"),
    ] {
        if versions.get(name) != Some(&requirement(metadata, package, name)?) {
            return Err(io::Error::other(format!(
                "{package} and jlreq disagree on {name}"
            )));
        }
    }
    Ok(versions)
}
