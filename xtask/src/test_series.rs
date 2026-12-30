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
    if let Some(steps) = layout(name) {
        return Ok(steps.to_vec());
    }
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

fn layout(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "conform-styles" => &[
            "nextest run --release --locked --no-tests=fail -p jlreq-core --lib -- --ignored --exact style::tests::product::every_style_has_the_required_outcome",
        ],
        "conform-tables" => &[
            "nextest run --locked --no-tests=fail -p jlreq-core --lib -- --ignored --exact spec::tests::tables::every_lookup_matches_both_transcriptions",
            "nextest run --release --no-tests=fail -p jlreq-core --test line_end_reduction -- --ignored --exact all_final_dot_pairs",
            "nextest run --release --no-tests=fail -p jlreq-core --test word_space_adjustment -- --ignored --exact all_two_space_lines",
            "nextest run --release --no-tests=fail -p jlreq-core --test numeric_unit_breaks -- --ignored --exact all_digit_unit_pairs",
        ],
        "conform-sentences" => &[
            "nextest run --release --no-tests=fail -p jlreq-core --test sentence_spacing -- --ignored --exact all_sentence_boundaries",
        ],
        "conform-tabs" => &[
            "nextest run --release --no-tests=fail -p jlreq-core --test tab_fields -- --ignored --exact all_tab_fields",
        ],
        "conform-orientation" => &[
            "nextest run --release --no-tests=fail -p jlreq-core --test western_orientation -- --ignored --exact all_western_runs",
        ],
        "conform-sublines" => &[
            "nextest run --release --no-tests=fail -p jlreq-core --test parallel_sublines -- --ignored --exact all_sublines",
        ],
        "conform-alignment" => &[
            "nextest run --release --no-tests=fail -p jlreq-core --test paragraph_alignment -- --ignored --exact all_indented_lines",
        ],
        "conform-jidori" => &[
            "nextest run --release --no-tests=fail -p jlreq-core --test jidori_spacing -- --ignored --exact all_jidori_runs",
        ],
        "conform-marks" => &[
            "nextest run --release --no-tests=fail -p jlreq-core --test annotation_geometry -- --ignored --exact all_annotation_cells",
        ],
        "conform-expansion" => &[
            "nextest run --release --no-tests=fail -p jlreq-core --test expansion_stages -- --ignored --exact all_expansion_stages",
        ],
        _ => return None,
    })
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
