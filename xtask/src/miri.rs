// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Bounded interpreted executions over arithmetic, break boundaries, annotation bases, tab reservations, region search and raw SFNT readers.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use crate::conform::Json;
use crate::kani::without_fractions;
use crate::process;
use crate::shared::{self, Gate};
use crate::write;

/// The nightly whose Miri interprets every selected execution.
pub const TOOLCHAIN: &str = "nightly-2026-10-01";

/// The interpreter the pinned nightly provides.
pub(crate) const MIRI_VERSION: &str = "miri 0.1.0 (21b707e3f9 2026-09-30)";

/// A required dynamic check, rather than a proof for inputs the tests do not execute.
pub(crate) const GATE: Gate = Gate {
    name: "miri-check",
    purpose: "every selected arithmetic, break-boundary, annotation-base, cluster-source refusal, tab-reservation, region and SFNT test runs once successfully under pinned Miri",
    reference: "xtask/src/miri.rs",
    run,
};

/// One crate's exact required interpreted test names.
struct Probe {
    package: &'static str,
    target: ProbeTarget,
    tests: &'static [&'static str],
}

enum ProbeTarget {
    Library,
    CorePublicApi,
}

const PROBES: &[Probe] = &[
    Probe {
        package: "jlreq-core",
        target: ProbeTarget::Library,
        tests: &[
            "arith::tests::byte_distance_stops_at_zero",
            "arith::tests::division_and_spec_units_preserve_their_boundaries",
            "arith::tests::every_operation_is_exact_below_its_ceiling_and_stops_at_it",
            "limits::tests::transition_charges_preserve_exact_limits_and_reject_overflow",
            "paragraph::tests::automatic_candidates_preserve_explicit_breaks_and_validate_offsets",
            "paragraph::tests::automatic_candidates_share_nested_and_ruby_run_restrictions",
            "paragraph::tests::automatic_formula_candidates_touch_math_tokens",
            "paragraph::tests::automatic_candidates_do_not_create_furiwake_sublines",
            "paragraph::tests::automatic_candidates_keep_group_ruby_and_undeclared_warichu_whole",
            "region::tests::a_fitting_region_beats_an_overfull_one",
            "region::tests::every_reachable_region_slot_is_considered",
            "region::tests::regions_are_never_empty",
            "region::tests::the_transition_budget_is_inclusive",
            "verify::tests::an_attachment_requires_a_nonempty_base_inside_its_line_and_construct",
            "pipeline::tests::ruby::ruby_on_a_furiwake_tail_uses_the_members_body",
            "pipeline::tests::ruby::ruby_on_suppressed_word_space_reserves_the_whole_reading",
            "pipeline::tests::ruby::group_ruby_on_suppressed_edge_spaces_keeps_the_reading_inside_the_line",
            "pipeline::tests::ruby::group_ruby_preserves_unsuppressed_spaces_and_underscores",
            "pipeline::tests::ruby::wide_ruby_pressure_advances_the_consumed_unit_once",
            "pipeline::tests::ruby::joint_fixed_parallel_phonetic_keeps_per_run_readings",
            "pipeline::tests::ruby::joint_serial_phonetic_uses_each_tab_separated_body_anchor",
            "pipeline::tests::ruby::joint_ruby_keeps_tabbed_parallel_jidori_floors",
            "pipeline::tests::ruby::joint_duplicate_ruby_shares_clearance_without_losing_attachments",
            "pipeline::tests::placement::line_tabs_character_marker_uses_the_rendered_warichu_position",
            "pipeline::tests::placement::line_tabs_ignore_internal_warichu_word_space_adjustments",
            "pipeline::tests::placement::line_tabs_justify_the_effective_extent_after_absorbing_prefix_expansion",
            "pipeline::tests::placement::joint_ruby_tabs_justify_the_effective_extent_after_absorbing_prefix_expansion",
            "pipeline::tests::placement::an_unattainable_start_tab_retains_prefix_expansion_capacity",
            "pipeline::tests::tab_expansion::start_tab_expansion_uses_only_consumed_unit_tail_boundaries",
            "pipeline::tests::tab_expansion::later_end_tab_keeps_the_attained_start_expansion_boundary",
            "pipeline::tests::tab_expansion::character_tab_expansion_fills_the_line_after_its_actual_marker",
            "pipeline::tests::tab_expansion::character_tab_found_marker_at_zero_field_offset_keeps_expansion",
            "pipeline::tests::tab_expansion::character_tab_missing_marker_keeps_end_fallback_and_lawful_shortfall",
            "pipeline::tests::tab_expansion::character_tab_parallel_marker_keeps_the_consumed_unit_tail_expansion",
            "pipeline::tests::placement::saturated_character_offset_does_not_claim_an_unattained_marker",
            "pipeline::tests::tab_expansion::character_then_center_tab_fills_the_line_and_keeps_both_anchors",
            "pipeline::tests::tab_expansion::center_tab_expansion_preserves_native_parity_for_an_odd_field",
            "pipeline::tests::tab_expansion::center_tab_expansion_crosses_its_gap_floor_without_extra_padding",
            "pipeline::tests::placement::oversized_center_body_does_not_claim_a_bounded_expansion_response",
            "pipeline::tests::placement::jidori_over_tab_and_warichu_keeps_end_target_and_reserved_tail",
            "pipeline::tests::placement::partial_jidori_inside_warichu_measures_the_existing_body_span",
            "pipeline::tests::placement::partial_jidori_keeps_an_offset_member_as_the_natural_start",
            "pipeline::tests::placement::shared_parallel_jidori_requests_use_one_physical_surplus",
            "pipeline::tests::placement::one_jidori_run_sums_its_allocations_to_the_same_parallel_unit",
            "pipeline::tests::placement::independent_parallel_and_serial_jidori_units_keep_separate_surpluses",
            "pipeline::tests::adjustment::source_member_body_distinguishes_line_and_structural_tabs",
            "pipeline::ruby::source_tests::malformed_private_clusters_are_refused_before_classification_and_composition",
            "pipeline::ruby::source_tests::malformed_private_annotation_clusters_are_refused_at_the_compose_boundary",
            "pipeline::ruby::source_tests::the_composer_can_be_reused_after_a_source_refusal",
            "pipeline::ruby::source_tests::the_cluster_limit_is_refused_before_malformed_source_is_scanned",
            "pipeline::ruby::source_tests::an_empty_paragraph_still_succeeds_with_zero_static_limits",
        ],
    },
    Probe {
        package: "jlreq",
        target: ProbeTarget::Library,
        tests: &[
            "sfnt::tests::a_collection_lists_the_directories_of_its_faces",
            "sfnt::tests::a_later_collection_list_replaces_the_first",
            "sfnt::tests::a_table_is_the_range_of_the_first_record_with_its_tag",
            "sfnt::tests::family_prefers_typographic_windows_english_and_falls_back_by_rank",
            "sfnt::tests::family_rejects_every_malformed_or_unusable_record",
            "sfnt::tests::metrics_prefer_os2_typo_values_and_require_head_and_hhea",
            "sfnt::tests::primitive_readers_reject_every_incomplete_value",
        ],
    },
    Probe {
        package: "jlreq-core",
        target: ProbeTarget::CorePublicApi,
        tests: &[
            "jidori_measures_resolved_tabs_and_reserves_only_real_shortfall",
            "jidori_tail_alignment_distinguishes_inside_and_outside_targets",
            "jidori_resolves_multiple_tabs_and_reserves_absorbed_character_shares",
            "jidori_ending_at_a_tab_reserves_width_before_the_outside_target",
            "successive_jidori_runs_preserve_actual_origins_and_previous_tab_anchors",
        ],
    },
];

/// Environment overrides are outside the interpreted contract.
pub(crate) const REMOVED: &[&str] = &[
    "MIRI",
    "MIRIFLAGS",
    "MIRI_DEFAULT_ARGS",
    "MIRI_SYSROOT",
    "MIRI_LIB_SRC",
    "MIRI_NO_STD",
    "MIRI_HOST_SYSROOT",
    "MIRI_TEST_TARGET",
    "MIRI_BE_RUSTC",
    "MIRI_CALLED_FROM_SETUP",
    "MIRI_CALLED_FROM_RUSTDOC",
    "MIRI_REPLACE_LIBRS_IF_NOT_TEST",
    "MIRI_BUILD_TEST_DEPS",
    "MIRI_LOCAL_CRATES",
    "MIRI_VERBOSE",
    "CARGO",
    "RUSTC",
    "RUSTDOC",
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_ENCODED_RUSTDOCFLAGS",
    "RUSTC_BOOTSTRAP",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
];

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if let Some(first) = arguments.first() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("miri-check takes no arguments, observed `{first}`"),
        ));
    }
    let root = shared::workspace_root()?;
    let mut findings = pinned_version(&root)?;
    if !findings.is_empty() {
        return Ok(findings);
    }
    println!("miri-check: {TOOLCHAIN}, {MIRI_VERSION}");
    let sysroot = owned_sysroot(&root)?;
    let environment = [("MIRI_SYSROOT", sysroot.as_os_str())];
    for probe in PROBES {
        let mut child_arguments: Vec<&OsStr> = [
            "run",
            TOOLCHAIN,
            "cargo",
            "miri",
            "test",
            "--locked",
            "--color",
            "never",
            "-p",
            probe.package,
        ]
        .map(OsStr::new)
        .to_vec();
        child_arguments.extend(
            match probe.target {
                ProbeTarget::Library => ["--lib"].as_slice(),
                ProbeTarget::CorePublicApi => ["--test", "public_api"].as_slice(),
            }
            .iter()
            .map(OsStr::new),
        );
        child_arguments.extend(["--all-features", "--", "--exact"].map(OsStr::new));
        child_arguments.extend(probe.tests.iter().map(OsStr::new));
        child_arguments.extend(
            [
                "--test-threads=1",
                "-Z",
                "unstable-options",
                "--format",
                "json",
            ]
            .map(OsStr::new),
        );
        println!(
            "miri-check: interpreting {} exact test(s) in {}",
            probe.tests.len(),
            probe.package
        );
        let finished =
            process::rustup_with_environment(&root, &child_arguments, REMOVED, &environment)?;
        let report = finished.stdout_text()?;
        findings.extend(report_findings(probe, report));
        if !finished.succeeded() {
            findings.push(format!(
                "miri-check: {} interpreter exited {:?}: {}",
                probe.package,
                finished.code,
                finished.stderr_text()?.trim()
            ));
        }
        println!("{report}");
    }
    Ok(findings)
}

fn pinned_version(root: &Path) -> io::Result<Vec<String>> {
    let version = process::rustup_without(
        root,
        &["run", TOOLCHAIN, "cargo", "miri", "--version"].map(OsStr::new),
        REMOVED,
    )?;
    if !version.succeeded() {
        return Err(io::Error::other(format!(
            "miri-check: pinned interpreter query exited {:?}: {}",
            version.code,
            version.stderr_text()?.trim()
        )));
    }
    Ok(version_findings(version.stdout_text()?))
}

fn owned_sysroot(root: &Path) -> io::Result<PathBuf> {
    let sysroot = root
        .join("target/miri-check")
        .join(TOOLCHAIN)
        .join("sysroot");
    write::directory(&sysroot)?;
    let setup = process::rustup_with_environment(
        root,
        &[
            "run",
            TOOLCHAIN,
            "cargo",
            "miri",
            "setup",
            "--print-sysroot",
        ]
        .map(OsStr::new),
        REMOVED,
        &[("MIRI_SYSROOT", sysroot.as_os_str())],
    )?;
    if !setup.succeeded() {
        return Err(io::Error::other(format!(
            "miri-check: owned sysroot setup exited {:?}: {}",
            setup.code,
            setup.stderr_text()?.trim()
        )));
    }
    if Path::new(setup.stdout_text()?.trim()) != sysroot {
        return Err(io::Error::other(format!(
            "miri-check: setup returned another sysroot: {}",
            setup.stdout_text()?.trim()
        )));
    }
    Ok(sysroot)
}

fn version_findings(report: &str) -> Vec<String> {
    if report.trim() == MIRI_VERSION {
        Vec::new()
    } else {
        vec![format!(
            "miri-check: {TOOLCHAIN} must provide `{MIRI_VERSION}`, observed `{}`",
            report.trim()
        )]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TestState {
    Pending,
    Running,
    Passed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SuiteState {
    Pending,
    Running,
    Passed,
}

fn count(record: &Json, key: &str) -> Option<usize> {
    record
        .get(key)
        .and_then(Json::as_integer)
        .and_then(|value| match usize::try_from(value) {
            Ok(value) => Some(value),
            Err(_outside_usize) => None,
        })
}

fn report_findings(probe: &Probe, report: &str) -> Vec<String> {
    let mut findings = Vec::new();
    let mut suite = SuiteState::Pending;
    let mut tests: BTreeMap<&str, TestState> = probe
        .tests
        .iter()
        .map(|name| (*name, TestState::Pending))
        .collect();
    if tests.is_empty() || tests.len() != probe.tests.len() {
        findings.push(format!(
            "{}: required test names must be nonempty and unique",
            probe.package
        ));
    }
    for (line, text) in report.lines().enumerate() {
        let at = format!("{}: Miri report at zero-based line {line}", probe.package);
        let record = match Json::parse(&without_fractions(text)) {
            Ok(record) => record,
            Err(error) => {
                findings.push(format!("{at}: invalid libtest JSON: {error:?}"));
                continue;
            },
        };
        if let Some(finding) = apply_record(&record, &mut suite, &mut tests) {
            findings.push(format!("{at}: {finding}"));
        }
    }
    if suite != SuiteState::Passed {
        findings.push(format!("{}: no completed successful suite", probe.package));
    }
    for (name, state) in tests {
        if state != TestState::Passed {
            findings.push(format!(
                "{}: required test `{name}` did not start and pass once",
                probe.package
            ));
        }
    }
    findings
}

fn apply_record(
    record: &Json,
    suite: &mut SuiteState,
    tests: &mut BTreeMap<&str, TestState>,
) -> Option<String> {
    match (
        record.get("type").and_then(Json::as_text),
        record.get("event").and_then(Json::as_text),
    ) {
        (Some("suite"), Some("started")) => {
            if *suite != SuiteState::Pending || count(record, "test_count") != Some(tests.len()) {
                return Some("suite must start once with every required test".to_owned());
            }
            *suite = SuiteState::Running;
        },
        (Some("test"), Some(event @ ("started" | "ok"))) => {
            let name = record.get("name").and_then(Json::as_text);
            let Some(state) = name.and_then(|name| tests.get_mut(name)) else {
                return Some(format!("unexpected test {name:?}"));
            };
            let transition = match (*state, event) {
                (TestState::Pending, "started") => Some(TestState::Running),
                (TestState::Running, "ok") => Some(TestState::Passed),
                _ => None,
            };
            match transition {
                Some(next) if *suite == SuiteState::Running => *state = next,
                Some(_) | None => {
                    return Some(format!(
                        "test {name:?} must start and succeed once inside its suite"
                    ));
                },
            }
        },
        (Some("suite"), Some("ok")) => {
            let counters_match = count(record, "passed") == Some(tests.len())
                && ["failed", "ignored", "measured"]
                    .iter()
                    .all(|key| count(record, key) == Some(0));
            if *suite != SuiteState::Running
                || !counters_match
                || tests.values().any(|state| *state != TestState::Passed)
            {
                return Some(
                    "suite must succeed once after every required test passes, with none failed, ignored or measured".to_owned(),
                );
            }
            *suite = SuiteState::Passed;
        },
        (kind, event) => {
            return Some(format!(
                "unsupported or unsuccessful libtest event {kind:?}/{event:?}"
            ));
        },
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{MIRI_VERSION, Probe, ProbeTarget, report_findings, run, version_findings};

    const PROBE: Probe = Probe {
        package: "jlreq-core",
        target: ProbeTarget::Library,
        tests: &["arith::tests::first", "region::tests::second"],
    };

    const PASSING: &str = concat!(
        "{\"type\":\"suite\",\"event\":\"started\",\"test_count\":2}\n",
        "{\"type\":\"test\",\"event\":\"started\",\"name\":\"arith::tests::first\"}\n",
        "{\"type\":\"test\",\"event\":\"ok\",\"name\":\"arith::tests::first\"}\n",
        "{\"type\":\"test\",\"event\":\"started\",\"name\":\"region::tests::second\"}\n",
        "{\"type\":\"test\",\"event\":\"ok\",\"name\":\"region::tests::second\"}\n",
        "{\"type\":\"suite\",\"event\":\"ok\",\"passed\":2,\"failed\":0,\"ignored\":0,\"measured\":0,\"filtered_out\":175,\"exec_time\":0.3443}\n",
    );

    #[test]
    fn only_the_pinned_interpreter_version_is_accepted() {
        assert_eq!(
            version_findings(&format!("{MIRI_VERSION}\n")),
            Vec::<String>::new()
        );
        assert_ne!(
            version_findings("miri 0.1.0 (another-compiler)"),
            Vec::<String>::new()
        );
        assert_ne!(version_findings(""), Vec::<String>::new());
        assert_ne!(
            version_findings(&format!("SKIPPED\n{MIRI_VERSION}")),
            Vec::<String>::new()
        );
    }

    #[test]
    fn arguments_are_refused_before_querying_the_interpreter() {
        let refused = run(&["--skip".to_owned()]).expect_err("arguments are not accepted");
        assert!(
            refused.to_string().contains("takes no arguments"),
            "{refused}"
        );
    }

    #[test]
    fn every_expected_test_must_start_and_succeed_once() {
        assert_eq!(report_findings(&PROBE, PASSING), Vec::<String>::new());
        for refused in [
            PASSING.replace("region::tests::second", "region::tests::unexpected"),
            PASSING.replace(
                "\"event\":\"ok\",\"name\":\"region::tests::second\"",
                "\"event\":\"ignored\",\"name\":\"region::tests::second\"",
            ),
            PASSING.replace(
                "\"event\":\"ok\",\"name\":\"region::tests::second\"",
                "\"event\":\"failed\",\"name\":\"region::tests::second\"",
            ),
            format!(
                "{PASSING}{{\"type\":\"test\",\"event\":\"ok\",\"name\":\"arith::tests::first\"}}\n"
            ),
            PASSING.replace(
                "{\"type\":\"test\",\"event\":\"started\",\"name\":\"region::tests::second\"}\n",
                "",
            ),
        ] {
            assert!(!report_findings(&PROBE, &refused).is_empty(), "{refused}");
        }
    }

    #[test]
    fn empty_missing_duplicate_failed_and_malformed_suites_are_refused() {
        for refused in [
            String::new(),
            PASSING.replace("\"test_count\":2", "\"test_count\":0"),
            PASSING.replace("\"passed\":2", "\"passed\":0"),
            PASSING.replace("\"failed\":0", "\"failed\":1"),
            PASSING.replace("\"ignored\":0", "\"ignored\":1"),
            PASSING.replace("\"measured\":0", "\"measured\":1"),
            PASSING.replace(
                "\"type\":\"suite\",\"event\":\"ok\"",
                "\"type\":\"suite\",\"event\":\"failed\"",
            ),
            format!("{PASSING}{PASSING}"),
            format!("{PASSING}not JSON\n"),
        ] {
            assert!(!report_findings(&PROBE, &refused).is_empty(), "{refused}");
        }
    }
}
