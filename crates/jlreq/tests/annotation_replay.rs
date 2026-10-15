// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The shared annotation exercise must enter every SDK construct even for empty or option-invalid inputs.
//!
//! Its reading variation is printable standard lower-hex formatting of at most four original bytes.
//! Generic fuzz input and existing separator regressions keep arbitrary controls and newlines.
//! Portable fixtures always run; a repository marker additionally binds their prefixes to the curated seeds.

mod annotation_support;

use annotation_support::{EXPECTED, ExerciseError, exercise};

const REPLAY_CASES: usize = 40;
const REPLAY_OWNERS: usize = 70;
const REPLAY_BUILDER_REFUSALS: usize = 20;
const REPLAY_RESOURCE_REFUSALS: usize = 40;
const INVALID_OPTIONS: &[u8] = b"\0\0\0\0\0\0\0\0";
const BASIC_PREFIX: &[u8] = b"\xe6\x97\xa5\xe6";
const VALID_BASIC_PREFIX: &[u8] = b"E B ";
const SCHEDULED_PREFIX: &[u8] = b"O\0\xe6\x97";
const CURATED_PREFIXES: [(&str, &[u8]); 3] = [
    ("basic", BASIC_PREFIX),
    ("valid_basic", VALID_BASIC_PREFIX),
    ("scheduled_geometry_capture", SCHEDULED_PREFIX),
];

#[test]
fn empty_input_exercises_all_eight_sdk_cases() -> Result<(), ExerciseError> {
    let report = exercise(&[])?;
    if report != EXPECTED {
        return Err(ExerciseError::Mismatch(
            "the shared SDK matrix is incomplete",
        ));
    }
    Ok(())
}

#[test]
fn five_reviewed_inputs_run_forty_sdk_cases_and_seventy_annotation_owners()
-> Result<(), ExerciseError> {
    let inputs: [&[u8]; 5] = [
        &[],
        INVALID_OPTIONS,
        BASIC_PREFIX,
        VALID_BASIC_PREFIX,
        SCHEDULED_PREFIX,
    ];
    let reports = inputs
        .into_iter()
        .map(exercise)
        .collect::<Result<Vec<_>, _>>()?;
    if reports.iter().any(|report| report != &EXPECTED) {
        return Err(ExerciseError::Mismatch(
            "a replay input skipped an SDK case",
        ));
    }
    let observed = annotation_support::ExerciseReport {
        normal_cases: reports.iter().map(|report| report.normal_cases).sum(),
        annotation_owners: reports.iter().map(|report| report.annotation_owners).sum(),
        builder_refusals: reports.iter().map(|report| report.builder_refusals).sum(),
        resource_refusals: reports.iter().map(|report| report.resource_refusals).sum(),
    };
    let required = annotation_support::ExerciseReport {
        normal_cases: REPLAY_CASES,
        annotation_owners: REPLAY_OWNERS,
        builder_refusals: REPLAY_BUILDER_REFUSALS,
        resource_refusals: REPLAY_RESOURCE_REFUSALS,
    };
    if observed != required {
        return Err(ExerciseError::Mismatch(
            "the native SDK replay count changed",
        ));
    }
    Ok(())
}

#[test]
fn repository_seed_prefixes_match_the_portable_inputs() -> Result<(), std::io::Error> {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "the crate has no repository or archive parent",
            )
        })?;
    let marker = match std::fs::metadata(repository.join("Justfile")) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !marker.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the repository marker is not a file",
        ));
    }
    for (name, prefix) in CURATED_PREFIXES {
        let bytes = std::fs::read(repository.join("fuzz/seeds/high_level_layout").join(name))?;
        if bytes.get(..prefix.len()) != Some(prefix) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("curated seed {name} changed its portable annotation prefix"),
            ));
        }
    }
    Ok(())
}
