// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Exercise the dependency checks through the same entry points as the release checks.

use std::ffi::OsStr;

#[test]
fn the_feature_matrix_runs_the_consumer_tests_before_feature_checks() {
    let plan = xtask::command(OsStr::new("just"), &[])
        .args(["--color", "never", "--dry-run", "feature-matrix"])
        .output();
    let runs_dependency_tests = plan.is_ok_and(|output| {
        output.status.success()
            && std::str::from_utf8(&output.stderr).is_ok_and(|commands| {
                commands.lines().next()
                    == Some("cargo run --quiet --locked -p xtask -- dependency-versions")
            })
    });
    assert!(runs_dependency_tests);
}
