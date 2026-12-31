// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the catalog that each full mutation run writes.

#[test]
fn a_full_run_needs_candidates_for_the_selected_package() {
    let scratch = xtask::write::Scratch::empty("mutation-catalog").expect("scratch directory");
    let path = scratch.path().join("catalog-v1.json");
    let arguments = ["jlreq".to_owned(), path.display().to_string()];
    let check = |catalog: &str| {
        xtask::write::file(&path, catalog.as_bytes()).expect("write catalog");
        xtask::gate("mutation-catalog")
            .map(|gate| (gate.run)(&arguments))
            .transpose()
    };
    let valid = r#"{
        "document_type": "rust-mutants/catalog", "schema_version": 1,
        "selection": {"packages": ["jlreq"]},
        "mutants": [{"package": "jlreq"}]
    }"#;
    assert_eq!(
        check(valid).expect("valid catalog"),
        Some(Vec::<String>::new())
    );
    for (original, changed, reason) in [
        ("/catalog", "/report", "unknown catalog format"),
        ("version\": 1", "version\": 2", "unknown catalog format"),
        (
            "[\"jlreq\"]",
            "[\"jlreq-core\"]",
            "unexpected package selection",
        ),
        (
            "[\"jlreq\"]",
            "[\"jlreq\", \"jlreq-core\"]",
            "unexpected package selection",
        ),
        ("[{\"package\": \"jlreq\"}]", "[]", "no candidates"),
        (
            "\"mutants\"",
            "\"missing\"",
            "missing or invalid candidate list",
        ),
        (
            "[{",
            "[{\"package\":\"jlreq-core\"},{",
            "unexpected candidate package",
        ),
        (
            "\"jlreq\"}]",
            "\"jlreq\"},{}]",
            "unexpected candidate package",
        ),
        (
            "[{\"package\": \"jlreq\"}]",
            "null",
            "missing or invalid candidate list",
        ),
    ] {
        let problems = check(&valid.replace(original, changed))
            .expect("read catalog")
            .expect("the mutation catalog gate");
        assert_eq!(
            problems,
            [format!("{}: {reason} for jlreq", path.display())]
        );
    }
    let error = check("{").expect_err("broken JSON");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("catalog-v1.json"));
}

fn commands(recipe: &[&str]) -> std::io::Result<String> {
    let output = xtask::command(std::ffi::OsStr::new("just"), &[])
        .args(["--color", "never", "--dry-run"])
        .args(recipe)
        .output()?;
    let plan = String::from_utf8(output.stderr).map_err(std::io::Error::other)?;
    if output.status.success() {
        Ok(plan)
    } else {
        Err(std::io::Error::other(plan))
    }
}

#[test]
fn only_full_runs_check_their_own_catalog_with_the_pinned_tools() {
    let setup = commands(&["mutation-setup"]).expect("plan the recipe");
    assert!(setup.contains(
        "rustup toolchain install 1.99.1 --profile minimal --component llvm-tools-preview"
    ));
    assert!(setup.contains("rustup run 1.99.1 cargo fetch --locked"));
    let runner = "rustup run 1.99.1 rust-mutants run --package 'jlreq-core'";
    let full = commands(&["_mutants", "jlreq-core", "3/4", "ci-3of4"]).expect("plan the recipe");
    let local = commands(&["_mutants", "jlreq-core"]).expect("plan the recipe");
    for plan in [&full, &local] {
        let mut lines = plan.lines();
        let run = lines.next().expect("start the runner");
        assert!(run.contains(runner));
        assert!(run.contains("--cfg jlreq_lean_vectors"));
        let id = run
            .split_once("--run-id '")
            .and_then(|(_, suffix)| suffix.strip_suffix('\''))
            .expect("run ID");
        assert_ne!(id, "");
        if plan == &local {
            assert!(
                id.strip_suffix('z')
                    .and_then(|stamp| stamp.split_once('t'))
                    .is_some_and(|(date, time)| {
                        date.len() == 8
                            && time.len() == 9
                            && date.bytes().chain(time.bytes()).all(|b| b.is_ascii_digit())
                    })
            );
        }
        let check = lines.next().expect("check the catalog");
        let path = format!("mutation-catalog 'jlreq-core' 'reports/mutation/{id}/catalog-v1.json'");
        assert!(check.ends_with(&path), "{check}");
        assert_eq!(lines.next(), None);
    }
    assert!(full.contains("--shard '3/4' --run-id 'ci-3of4'"));
    assert!(!local.contains("--shard"));
    let smoke = commands(&["_mutants-smoke", "jlreq-core", "main"]).expect("plan the recipe");
    assert!(smoke.contains(runner));
    assert!(smoke.contains("--changed-from 'main'"));
    assert!(!smoke.contains("mutation-catalog"));
    #[cfg(unix)]
    check_failure_status();
}

#[cfg(unix)]
fn check_failure_status() {
    let script = r#"case "$0" in
    *"rust-mutants run "*) exit 0 ;;
    *"mutation-catalog "*) exit 42 ;;
    *) exit 43 ;;
esac"#;
    let result = xtask::command(std::ffi::OsStr::new("just"), &[])
        .args([
            "--shell",
            "sh",
            "--shell-arg=-c",
            "--shell-arg",
            script,
            "_mutants",
            "jlreq",
        ])
        .output();
    assert!(result.is_ok_and(|run| run.status.code() == Some(42)));
}
