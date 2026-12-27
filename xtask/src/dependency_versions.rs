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
    let root = workspace_root()?;
    let metadata = workspace_metadata(&root)?;
    let versions = lower_bounds(&metadata)?;
    println!("dependency-versions: {versions:?}");
    if arguments.is_empty() {
        if versions.get("icu_segmenter") == Some(&COMPATIBLE_ICU) {
            return Err(io::Error::other(
                "choose a compatible ICU4X release above the minimum",
            ));
        }
        let lock = std::fs::read(root.join("Cargo.lock"))?;
        for (label, manifest) in consumer_manifests(&versions) {
            let scratch = root.join("target").join(format!("dependency-{label}"));
            crate::write::file(&scratch.join("Cargo.toml"), manifest.as_bytes())?;
            crate::write::file(&scratch.join("Cargo.lock"), &lock)?;
        }
    }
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
        .filter(|version| {
            let mut fields = version.split('.');
            fields.clone().count() == 3
                && fields.all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
        })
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

const SUITES: [&str; 7] = [
    "high_level",
    "break_boundaries",
    "bidi_lines",
    "caret_ligatures",
    "replay",
    "public_contracts",
    "unicode_operations",
];

const COMPATIBLE_ICU: &str = "2.4.0";

fn consumer_manifests(versions: &Versions<'_>) -> [(&'static str, String); 2] {
    let mut compatible = versions.clone();
    compatible.insert("icu_segmenter", COMPATIBLE_ICU);
    let suites = SUITES
        .map(|name| {
            format!("[[test]]\nname = '{name}'\npath = '../../crates/jlreq/tests/{name}.rs'")
        })
        .join("\n");
    [("lower", versions), ("compatible", &compatible)].map(|(label, pins)| {
        let requirements = pins
            .iter()
            .map(|(name, version)| {
                format!("{name} = {{ version = '={version}', default-features = false }}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let manifest = format!(
            "[package]\n\
             name = 'layout-consumer-{label}'\n\
             version = '0.0.0'\n\
             edition = '2024'\n\
             rust-version = '1.88'\n\
             publish = false\n\
             autotests = false\n\
             [workspace]\n\
             resolver = '3'\n\
             [features]\n\
             default = ['system-fonts']\n\
             system-fonts = ['jlreq/system-fonts']\n\
             [dependencies]\n\
             jlreq = {{ path = '../../crates/jlreq' }}\n\
             jlreq-core = {{ path = '../../crates/jlreq-core' }}\n\
             {requirements}\n\
             [dev-dependencies]\n\
             font-test-data = '=0.10.1'\n\
             rwml-fonts = '=0.1.5'\n\
             {suites}\n"
        );
        (label, manifest)
    })
}

#[cfg(test)]
mod tests {
    use super::{Json, requirement};

    #[test]
    fn consumers_exercise_the_lower_bounds_and_a_different_compatible_release() {
        let versions = super::Versions::from([
            ("icu_segmenter", "2.3.0"),
            ("harfrust", "0.16.2"),
            ("sha2", "0.11.3"),
            ("unicode-bidi", "0.3.18"),
            ("fontique", "0.11.1"),
        ]);
        let manifests = super::consumer_manifests(&versions);
        for ((_, manifest), icu) in manifests.iter().zip(["2.3.0", "2.4.0"]) {
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("jlreq/system-fonts"));
            for (name, version) in &versions {
                let expected = if *name == "icu_segmenter" {
                    icu
                } else {
                    version
                };
                assert!(manifest.contains(&format!("{name} = {{ version = '={expected}'")));
            }
            assert!(manifest.contains("tests/unicode_operations.rs"));
            assert!(manifest.contains("tests/high_level.rs"));
            assert_eq!(manifest.matches("[[test]]").count(), 7);
        }
    }

    #[test]
    fn a_consumer_must_pin_one_complete_release_per_range() {
        let accepts = |range: &str| {
            let dep = Json::Object(vec![
                ("name".into(), Json::Text("icu_segmenter".into())),
                ("req".into(), Json::Text(range.into())),
            ]);
            let package = Json::Object(vec![
                ("name".into(), Json::Text("jlreq".into())),
                ("dependencies".into(), Json::Array(vec![dep])),
            ]);
            let data = Json::Object(vec![("packages".into(), Json::Array(vec![package]))]);
            requirement(&data, "jlreq", "icu_segmenter").map(str::to_owned)
        };
        assert!(matches!(accepts("^2.3.0").as_deref(), Ok("2.3.0")));
        for unsupported in [
            "=2.3.0",
            "~2.3.0",
            "*",
            "^2",
            "^2.3",
            "^2.3.0, <2.4.0",
            "^2.3.*",
        ] {
            assert_eq!(
                accepts(unsupported).err().map(|error| error.kind()),
                Some(std::io::ErrorKind::Other)
            );
        }
    }
}
