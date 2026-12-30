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
    if let Some(steps) = layout(name).or_else(|| protocol(name)) {
        return Ok(steps.to_vec());
    }
    let workspace = match name {
        "kani-runner" => {
            return Ok(vec![
                "test -p xtask --lib kani::tests::conformance_proofs_run_through_the_required_gate -- --ignored --exact --nocapture",
            ]);
        },
        "smt-selftest" => {
            return Ok(vec![
                "nextest run --locked -p xtask --lib --no-tests=fail --ignore-default-filter -- --ignored --exact smt::tests::the_solver_proves_production_and_rejects_a_changed_multiplication",
            ]);
        },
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
        "conform-ruby" => &[
            "nextest run --release --no-tests=fail -p jlreq-core --test group_ruby -- --ignored --exact all_group_positions",
            "nextest run --no-tests=fail -p jlreq-core --test group_ruby -- --exact no_interior_break_can_split_a_group",
            "nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::checked_ruby_routes_agree_and_propagate_errors",
            "nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::ruby::source_tests::serial_readings_require_a_nonempty_base_inside_the_line",
            "nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::ruby::source_tests::both_roles_keep_the_slots_of_each_source_in_both_modes",
            "nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::phonetic_overrides_cannot_hide_a_base_outside_the_line",
            "nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::suppressed_spaces_keep_the_reading_clearance_for_each_ruby_kind",
            "nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::joint_duplicate_ruby_shares_clearance_without_losing_attachments",
            "nextest run --release --no-tests=fail -p jlreq-core --test ruby_runs -- --ignored --exact all_ruby_runs",
        ],
        _ => return None,
    })
}

fn protocol(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "conform" => &[
            "nextest run --locked --no-tests=fail -p jlreq-conformance --bin jlreq-conformance -- --exact tests::suite_limits_never_turn_a_prefix_into_a_complete_run",
            "nextest run --locked --no-tests=fail -p jlreq-conformance --bin jlreq-conformance -- --exact tests::each_suite_field_rejects_a_wrong_json_type",
            "nextest run --locked --no-tests=fail -p jlreq-conformance --bin jlreq-sample-engine -- --exact tests::invalid_paragraph_values_return_the_first_protocol_error",
        ],
        "document-peers" => &[
            "nextest run --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact wire_measurements_match_all_six_pairs",
            "nextest run --release --test-threads=1 --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol wire_document_",
            "nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact wire_document_refuses_a_fitting_paragraph_after_eight_million_inspections",
            "nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_sample",
            "nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_haskell",
            "nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_ocaml_through_the_widow_budget",
            "nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_ocaml_recovery_after_refusal",
            "nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_ocaml_search_limits",
            "nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact document_limits_match_racket",
        ],
        "document-lock" => &[
            "nextest run --release --locked --no-tests=fail -p jlreq-conformance --test behavior_lock -- --ignored --exact document_limits_match_the_recorded_engine_responses",
        ],
        _ => return None,
    })
}

fn require_kani_test(root: &std::path::Path, args: &[&OsStr]) -> io::Result<()> {
    let mut listing = args.to_vec();
    listing.push(OsStr::new("--list"));
    let tests = process::cargo(root, &listing, &[])?;
    let expected = "kani::tests::conformance_proofs_run_through_the_required_gate: test";
    if tests.succeeded() && tests.stdout_text()?.lines().any(|line| line == expected) {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "missing {expected}\n{}",
        tests.stderr_text()?
    )))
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
        if name == "kani-runner" {
            require_kani_test(&root, &args)?;
        }
        if process::cargo_shown_without(&root, &args, &[])? != Some(0) {
            return Err(io::Error::other(format!("cargo {command} failed")));
        }
    }
    Ok(Vec::new())
}
