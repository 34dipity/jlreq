// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keep the Cargo arguments for a named test sequence in execution order.

use std::ffi::OsStr;
use std::io;

use crate::{Gate, process, shared};

pub(crate) const GATE: Gate = Gate {
    name: "test-series",
    purpose: "the selected Cargo tests passed",
    reference: "CONTRIBUTING.md",
    run,
};

/// Return the Cargo arguments in the order that the recipe runs them.
///
/// # Errors
///
/// Reject a name that selects no sequence.
pub fn test_commands(name: &str) -> io::Result<Vec<&'static str>> {
    let workspace = match name {
        "test" => "nextest run --workspace --all-features",
        "test-ci" => "nextest run --profile ci --workspace --all-features",
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("unknown test sequence {name:?}"),
            ));
        },
    };
    Ok(vec![
        workspace,
        "nextest run --no-tests=fail -p jlreq-core --lib -- --ignored --exact pipeline::tests::ten_thousand_cluster_standard_paragraph_stays_below_the_search_budget",
        "nextest run --no-tests=fail --release -p jlreq-core --lib -- --ignored --exact pipeline::tests::zero_width_pathological_paragraph_stops_at_the_default_search_budget",
        "test -p jlreq-conformance --test transport --all-features",
        "test --workspace --doc --all-features",
    ])
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let [name] = arguments else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: test-series NAME",
        ));
    };
    let root = shared::workspace_root()?;
    for command in test_commands(name)? {
        let args = command
            .split_ascii_whitespace()
            .map(OsStr::new)
            .collect::<Vec<_>>();
        if process::cargo_shown_without(&root, &args, &[])? != Some(0) {
            return Err(io::Error::other(format!("cargo {command} failed")));
        }
    }
    Ok(Vec::new())
}
