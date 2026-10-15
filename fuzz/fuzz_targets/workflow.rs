// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Preserve workflow job boundaries and round-trip each source projection.

#![no_main]

use xtask::workflow::{Job, Workflow};

const JOBS_HEADER: &str = "jobs:\n";
const JOB_INDENT: usize = 2;
const STEP_KEYS: &[&str] = &[
    "name",
    "uses",
    "run",
    "if",
    "shell",
    "working-directory",
    "persist-credentials",
];

fn same_job(before: &Job<'_>, after: &Job<'_>) {
    assert_eq!(before.name(), after.name(), "a job key changed");
    assert_eq!(
        before.condition(),
        after.condition(),
        "a job condition changed"
    );
    assert_eq!(before.needs(), after.needs(), "job dependencies changed");
    assert_eq!(before.steps().len(), after.steps().len(), "steps were lost");
    for (before_step, after_step) in before.steps().iter().zip(after.steps()) {
        for key in STEP_KEYS {
            assert_eq!(
                before_step.value(key),
                after_step.value(key),
                "step `{key}` changed"
            );
            assert_eq!(
                before_step.annotated_value(key),
                after_step.annotated_value(key),
                "step `{key}` annotation changed"
            );
        }
    }
}

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };
    let workflow = Workflow::parse(source);
    let lines: Vec<&str> = source.lines().collect();
    let mut previous = 0;
    for job in workflow.jobs() {
        assert!(
            job.line() > previous,
            "job declarations are out of source order"
        );
        previous = job.line();
        let Some(start) = job.line().checked_sub(1) else {
            return;
        };
        assert!(
            lines.get(start).is_some(),
            "a job declaration is outside its source"
        );
        let Some(line) = lines.get(start) else {
            return;
        };
        assert_eq!(line.trim(), format!("{}:", job.name()));
        assert_eq!(
            line.bytes().take_while(|byte| *byte == b' ').count(),
            JOB_INDENT,
            "a job is not at the supported declaration depth"
        );
        let mut projected = JOBS_HEADER.to_owned();
        for projected_line in lines.iter().skip(start) {
            projected.push_str(projected_line);
            projected.push('\n');
        }
        let round_trip = Workflow::parse(&projected);
        assert!(!round_trip.jobs().is_empty(), "a projected job was lost");
        let Some(first) = round_trip.jobs().first() else {
            return;
        };
        same_job(job, first);
    }
});
