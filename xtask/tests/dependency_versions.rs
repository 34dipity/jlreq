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

#[cfg(unix)]
#[test]
fn the_msrv_check_reports_core_failures_with_the_workspace_lint_levels() {
    let probe = r#"
if [ "$0" = "cargo msrv verify --path crates/jlreq-core" ] && [ -z "${RUSTFLAGS-}" ]; then
    exit 42
fi"#;
    let result = xtask::command(OsStr::new("just"), &[])
        .args([
            "--shell",
            "sh",
            "--shell-arg=-c",
            "--shell-arg",
            probe,
            "msrv",
        ])
        .env_remove("RUSTFLAGS")
        .output();
    assert!(result.is_ok_and(|output| output.status.code() == Some(42)));
}
