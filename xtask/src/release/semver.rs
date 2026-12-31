// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare the public names and the release series before invoking cargo-semver-checks.

use crate::{Gate, api, process, repository, shared};
use std::{ffi::OsStr, fs, io, path::Path};

pub(crate) const GATE: Gate = Gate {
    name: "release-semver",
    purpose: "the public API and the release series match the compatibility policy",
    reference: "docs/public-api.toml",
    run,
};

fn run(args: &[String]) -> io::Result<Vec<String>> {
    if !args.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected no arguments",
        ));
    }
    let root = shared::workspace_root()?;
    let products = repository::release_manifest_violations(&root)?;
    if !products.is_empty() {
        return Ok(products);
    }
    let control = fs::read_to_string(root.join(GATE.reference))?;
    let published = compare_with_registry(&control, super::VERSION)?;
    let violations = (api::GATE.run)(&[])?;
    if !violations.is_empty() {
        return Ok(violations);
    }
    let baseline =
        process::environment("JLREQ_SEMVER_BASELINE_ROOT").filter(|value| !value.is_empty());
    if let Some(path) = baseline.as_deref().map(Path::new) {
        let metadata = fs::metadata(path).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("API baseline {}: {error}", path.display()),
            )
        })?;
        if !metadata.is_dir() && !metadata.is_file() {
            return Err(io::Error::other(format!(
                "expected an API baseline file or directory at {}",
                path.display()
            )));
        }
    } else if !published {
        println!("The release series starts with {}.", super::VERSION);
        return Ok(Vec::new());
    }
    for name in ["jlreq-core", "jlreq"] {
        compare(&root, name, baseline.as_deref())?;
    }
    Ok(Vec::new())
}

fn compare_with_registry(control: &str, version: &str) -> io::Result<bool> {
    let field = |key: &str| {
        let mut rows = control
            .lines()
            .filter_map(|line| line.split_once('='))
            .filter(|(name, _)| name.trim() == key);
        match (rows.next(), rows.next()) {
            (Some((_, value)), None) => shared::basic_string(value),
            _ => None,
        }
        .ok_or_else(|| io::Error::other(format!("expected one string for {key}")))
    };
    let baseline = field("baseline_version")?;
    let line = field("compatible_series")?;
    let series = format!("{line}.");
    for candidate in [baseline, version] {
        let patch = candidate
            .strip_prefix(&series)
            .and_then(|suffix| suffix.split(['-', '+']).next());
        if !patch.is_some_and(|value| {
            !value.is_empty() && value.bytes().all(|digit| digit.is_ascii_digit())
        }) {
            return Err(io::Error::other(format!(
                "version {candidate} is outside the {line}.x series"
            )));
        }
    }
    Ok(version != baseline)
}

fn compare(root: &Path, name: &str, baseline: Option<&OsStr>) -> io::Result<()> {
    let manifest = format!("crates/{name}/Cargo.toml");
    let mut args = vec![
        "semver-checks",
        "check-release",
        "--manifest-path",
        &manifest,
        "--package",
        name,
        "--release-type",
        "patch",
        "--all-features",
    ]
    .into_iter()
    .map(OsStr::new)
    .collect::<Vec<_>>();
    if let Some(path) = baseline {
        args.extend([OsStr::new("--baseline-root"), path]);
    }
    let output = process::cargo(root, &args, &[("RUSTDOCFLAGS", OsStr::new(""))])?;
    print!("{}", output.stdout_text()?);
    eprint!("{}", output.stderr_text()?);
    if !output.succeeded() {
        return Err(io::Error::other(format!(
            "compatibility check failed for {name}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_control_requires_one_baseline_and_one_compatible_series() {
        let control = "baseline_version = \"0.2.4\"\ncompatible_series = \"0.2\"\n";
        let compare = super::compare_with_registry;
        assert!(!compare(control, "0.2.4").expect("valid release series"));
        assert!(compare(control, "0.2.5").expect("valid release series"));
        assert!(compare(control, "0.2.5-rc.1").expect("valid release series"));
        compare(control, "0.21.0").expect_err("reject invalid input");
        for invalid in [
            String::new(),
            control.replace("0.2.4", "0.21.4"),
            control.replace("0.2.4", ""),
            control.replace("0.2.4", "0.2."),
            control.replace("0.2.4", "0.2.x"),
            control.replace("0.2.4", "0.2.4.5"),
            format!("{control}{control}"),
            format!("{control}baseline_version = 3"),
            format!("{control}compatible_series = \"0.2\""),
        ] {
            compare(&invalid, "0.2.4").expect_err("reject invalid input");
        }
    }
}
