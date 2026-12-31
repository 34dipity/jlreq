// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Census comparisons distinguish genuine differences from tool failures.

#![cfg(unix)]

mod check_support;

use check_support::{ensure, ensure_eq};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Output;
use xtask::{command, environment, write};

fn executable(path: &Path, text: &str) -> io::Result<()> {
    write::file(path, text.as_bytes())?;
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions)
}

const REVISION: &str = "4732136cf71834b7658e238ec764916e5b7d907b";

struct Census {
    root: write::Scratch,
    path: OsString,
}

impl Census {
    #[track_caller]
    fn new(diff: &str) -> io::Result<Self> {
        let caller = std::panic::Location::caller();
        let root = write::Scratch::empty(&format!("census-{}", caller.line()))?;
        let commands = root.path().join("bin");
        write::directory(&commands)?;
        executable(
            &commands.join("git"),
            &format!(
                r#"#!/bin/sh
set -eu
case "$3" in
rev-parse) echo {REVISION} ;;
status) exit 0 ;;
*) exit 2 ;;
esac
"#
            ),
        )?;
        let target = root.path().join("target/debug");
        write::directory(&target)?;
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_xtask"), target.join("xtask"))?;
        executable(&commands.join("diff"), &format!("#!/bin/sh\n{diff}\n"))?;
        executable(
            &root.path().join("probe"),
            "#!/bin/sh\nset -eu\ncase $1 in\n\
             kinds) printf 'kind%02d\\n' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 ;;\n\
             generate) cat requests ;;\n\
             normalize) cat ;;\n\
             *) exit 2 ;;\nesac\n",
        )?;
        write::file(
            &root.path().join("requests"),
            envelope("a", "request", "{}").as_bytes(),
        )?;
        for (name, advance) in [("first", 1_u8), ("second", 2_u8)] {
            let body = format!(r#"{{"advance":{advance}}}"#);
            write::file(
                &root.path().join(format!("{name}.answers")),
                envelope("a", "response", &body).as_bytes(),
            )?;
            executable(
                &root.path().join(name),
                &format!("#!/bin/sh\ncat > /dev/null\ncat {name}.answers\n"),
            )?;
        }
        let mut paths = vec![commands];
        paths.extend(std::env::split_paths(
            &environment("PATH").unwrap_or_default(),
        ));
        Ok(Self {
            root,
            path: std::env::join_paths(paths).map_err(io::Error::other)?,
        })
    }

    fn run(&self) -> io::Result<Output> {
        command(OsStr::new("sh"), &[])
            .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../engines/census-all.sh"))
            .args([
                "./probe",
                "committed.md",
                "First=./first",
                "Second=./second",
            ])
            .current_dir(self.root.path())
            .env("PATH", &self.path)
            .output()
    }
}

fn diagnostic(output: &Output) -> io::Result<String> {
    String::from_utf8(output.stderr.clone()).map_err(io::Error::other)
}

fn envelope(id: &str, key: &str, body: &str) -> String {
    format!(
        "{{\"id\":\"{id}\",\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"{key}\":{body}}}\n"
    )
}

#[track_caller]
fn compare(requests: &str, left: &str, right: &str, report: &str) -> io::Result<(Output, String)> {
    let caller = std::panic::Location::caller();
    let scratch = write::Scratch::empty(&format!("census-answers-{}", caller.line()))?;
    for (file, contents) in [("requests", requests), ("left", left), ("right", right)] {
        write::file(&scratch.path().join(file), contents.as_bytes())?;
    }
    let output = command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
        .args(["census", "requests", "left", "right", report])
        .current_dir(scratch.path())
        .output()?;
    let path = scratch.path().join(report);
    let difference = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::IsADirectory
            ) =>
        {
            String::new()
        },
        Err(error) => return Err(error),
    };
    Ok((output, difference))
}

#[test]
fn the_census_and_its_summary_name_the_paragraph_protocol() -> io::Result<()> {
    let census = Census::new("exit 2")?;
    let output = command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
        .args([
            "census-all",
            "./probe",
            "committed.md",
            "First=./first",
            "Second=./second",
        ])
        .current_dir(census.root.path())
        .env("PATH", &census.path)
        .output()?;
    let report = fs::read_to_string(census.root.path().join("target/census/conformance-run.md"))?;
    ensure_eq!(output.status.code(), Some(1));
    ensure!(report.contains(REVISION));
    let summary = include_str!("../../docs/generated/conformance-summary.md");
    let line = "Protocol `jlreq.conformance.paragraph/1`, specification `jlreq-2020-08-11+unicode-17.0.0`.";
    ensure_eq!(report.lines().filter(|&header| header == line).count(), 1);
    ensure_eq!(summary.lines().filter(|&header| header == line).count(), 1);
    Ok(())
}

#[test]
fn census_pairs_responses_by_request_id_and_preserves_array_order() -> io::Result<()> {
    let requests = [
        envelope("a", "request", "{}"),
        envelope("b", "request", "{}"),
    ]
    .concat();
    let layout = envelope("a", "response", r#"{"lines":[1,2],"diagnostics":[]}"#);
    let refusal = envelope(
        "b",
        "response",
        r#"{"refusal":{"code":"break","range":[0,1]}}"#,
    );
    let left = format!("{layout}{refusal}");
    let reordered = [
        refusal,
        envelope("a", "response", r#"{"diagnostics":[],"lines":[1,2]}"#),
    ]
    .concat();
    let (same, empty) = compare(&requests, &left, &reordered, "result")?;
    ensure!(same.status.success(), "{}", diagnostic(&same)?);
    ensure!(empty.is_empty());
    let reversed = reordered.replace("[1,2]", "[2,1]");
    let (different, diff) = compare(&requests, &left, &reversed, "result")?;
    ensure!(!different.status.success());
    ensure!(diagnostic(&different)?.contains("1 differing response"));
    ensure!(
        diff.contains("a $.response.lines[0]") && diff.contains("[1,2]") && diff.contains("[2,1]")
    );
    ensure!(!diff.contains("refusal"));
    let (refused, codes) = compare(
        &requests,
        &left,
        &reordered.replace("break", "range"),
        "result",
    )?;
    ensure!(!refused.status.success());
    ensure!(codes.contains("b $.response.refusal.code") && codes.contains("break"));
    Ok(())
}

#[test]
fn every_census_response_ends_with_a_line_feed() {
    let requests = [
        envelope("a", "request", "{}"),
        envelope("b", "request", "{}"),
    ]
    .concat();
    let answers = [
        envelope("a", "response", "{}"),
        envelope("b", "response", "{}"),
    ]
    .concat();
    let truncated = answers.trim_end_matches('\n');
    for (left, right) in [
        (answers.as_str(), truncated),
        (truncated, answers.as_str()),
        (truncated, truncated),
    ] {
        let (output, _) = compare(&requests, left, right, "result").expect("unterminated stream");
        let message = diagnostic(&output).expect("diagnostic");
        assert_eq!(output.status.code(), Some(1));
        assert!(message.contains(":2: missing line feed"), "{message}");
    }
    let (valid, _) = compare(
        requests.trim_end_matches('\n'),
        &answers,
        &answers,
        "result",
    )
    .expect("complete responses");
    assert!(valid.status.success());
}

#[test]
fn a_difference_report_cannot_replace_any_input() {
    use std::os::unix::fs::{MetadataExt as _, symlink};

    let census = Census::new("exit 2").expect("comparison files");
    let root = census.root.path();
    let inputs = ["requests", "first.answers", "second.answers"];
    let inode = |path: &Path| fs::metadata(path).expect("file identity").ino();
    for input in inputs {
        let file = root.join(input);
        let bytes = fs::read(&file).expect("input");
        let identity = inode(&file);
        let link = root.join(format!("{input}-symbolic"));
        let alias = root.join(format!("{input}-hard"));
        symlink(&file, &link).expect("symbolic link");
        fs::hard_link(&file, &alias).expect("hard link");
        for path in [&file, &link, &alias] {
            let output = command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
                .arg("census")
                .args(inputs)
                .arg(path)
                .current_dir(root)
                .output()
                .expect("run comparison");
            assert_eq!(fs::read(&file).expect("original input"), bytes);
            assert_eq!(inode(path), identity);
            assert_eq!(output.status.code(), Some(1));
            assert!(diagnostic(&output).expect("diagnostic").contains("input"));
        }
        assert!(fs::symlink_metadata(link).expect("link").is_symlink());
    }
}

#[test]
fn a_failed_comparison_preserves_the_last_complete_report() {
    let census = Census::new("exit 2").expect("comparison files");
    let root = census.root.path();
    let run = || {
        command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
            .args([
                "census",
                "requests",
                "first.answers",
                "second.answers",
                "changes",
            ])
            .current_dir(root)
            .output()
            .expect("run comparison")
    };
    let report = root.join("changes");
    assert_eq!(run().status.code(), Some(1));
    let previous = fs::read_to_string(&report).expect("previous report");
    assert!(previous.contains("a $.response.advance"));
    let second = root.join("second.answers");
    let valid = envelope("a", "response", r#"{"advance":3}"#);
    write::file(&second, format!("{valid}{{\n").as_bytes()).expect("broken answer");
    let failed = run();
    assert_eq!(failed.status.code(), Some(1));
    assert!(diagnostic(&failed).expect("error").contains("invalid JSON"));
    assert_eq!(
        fs::read_to_string(&report).expect("complete report"),
        previous
    );
    let first = fs::read(root.join("first.answers")).expect("first answer");
    write::file(&second, &first).expect("matching answers");
    for _ in 0..2 {
        assert!(run().status.success());
        assert_eq!(fs::metadata(&report).expect("empty report").len(), 0);
    }
}

#[test]
fn census_rejects_broken_id_sets_and_comparison_failures() -> io::Result<()> {
    let request = envelope("a", "request", "{}");
    let requests = [request.as_str(), &envelope("b", "request", "{}")].concat();
    let first = envelope("a", "response", r#"{"lines":[]}"#);
    let answers = [
        first.as_str(),
        &envelope("b", "response", r#"{"lines":[]}"#),
    ]
    .concat();
    for (candidate, reason) in [
        (first.repeat(2), "duplicate response"),
        (first.clone(), "missing response"),
        (
            [first, envelope("c", "response", "{}")].concat(),
            "unexpected response",
        ),
        (String::from("{\n"), "invalid JSON"),
        (request.clone(), "invalid response"),
    ] {
        for (left, right) in [(&answers, &candidate), (&candidate, &answers)] {
            let (output, _) = compare(&requests, left, right, "result")?;
            let said = diagnostic(&output)?;
            ensure!(!output.status.success() && said.contains(reason), "{said}");
            ensure!(!said.contains("differing response"), "{said}");
        }
    }
    for (input, reason) in [
        (String::new(), "empty"),
        (request.repeat(2), "duplicate request"),
    ] {
        let (output, _) = compare(&input, &answers, &answers, "result")?;
        let said = diagnostic(&output)?;
        ensure!(!output.status.success() && said.contains(reason), "{said}");
    }
    let (failed, _) = compare(&requests, &answers, &answers, ".")?;
    ensure!(!failed.status.success() && diagnostic(&failed)?.contains("could not run"));
    Ok(())
}

#[test]
fn the_revision_of_a_comparison_cannot_identify_a_prebuilt_engine() {
    let census = Census::new("exit 2").expect("census commands");
    let root = census.root.path();
    let report = root.join("target/census/conformance-run.md");
    let direct = census.run().expect("direct comparison");
    assert_eq!(direct.status.code(), Some(1));
    let label = "The revision identifies the checkout that ran the comparison.";
    assert!(
        fs::read_to_string(&report)
            .expect("prebuilt inputs")
            .contains(label)
    );
    let just = r"#!/bin/sh
set -eu
echo 'a First=./first' > target/census/engines.txt
echo 'b Second=./second' >> target/census/engines.txt
";
    executable(&root.join("bin/just"), just).expect("engine build");
    let built = command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
        .args(["census-all", "./probe", "committed.md", "--build"])
        .current_dir(root)
        .env("PATH", &census.path)
        .output()
        .expect("build and compare");
    assert_eq!(built.status.code(), Some(1));
    let after = fs::read_to_string(&report).expect("local build");
    assert!(after.contains(REVISION));
    assert!(!after.contains(label));
}

#[test]
fn a_census_checks_the_source_before_and_after_building_the_engines() {
    let census = Census::new("exit 2").expect("census commands");
    let root = census.root.path();
    let build = |script: &str| {
        executable(&root.join("bin/just"), script).expect("build command");
        command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
            .args(["census-all", "./probe", "committed.md", "--build"])
            .current_dir(root)
            .env("PATH", &census.path)
            .output()
            .expect("census command")
    };
    let compile = r#"#!/bin/sh
set -eu
test "$1" = _build-census
test -s target/census/running
echo 'a First=./first' > target/census/engines.txt
echo 'b Second=./second' >> target/census/engines.txt
"#;
    let git = root.join("bin/git");
    let replacement = fs::read_to_string(&git)
        .expect("Git command")
        .replace(REVISION, &"b".repeat(40));
    let changed = build(&format!(
        "{compile}cat >bin/git <<'END'\n{replacement}END\n"
    ));
    assert_eq!(
        fs::read_to_string(git).expect("changed revision"),
        replacement
    );
    assert_eq!(changed.status.code(), Some(1));
    assert!(diagnostic(&changed).expect("diagnostic").contains(REVISION));
    assert!(
        !root
            .join("target/census/kinds")
            .try_exists()
            .expect("probe output")
    );
    let failed = build("#!/bin/sh\nexit 7\n");
    assert_eq!(failed.status.code(), Some(1));
    assert!(
        diagnostic(&failed)
            .expect("build failure")
            .contains("_build-census")
    );
    let measured = build(compile);
    assert_eq!(measured.status.code(), Some(1));
    assert!(
        diagnostic(&measured)
            .expect("counts")
            .contains("First and Second differ on 14 requests")
    );
}

#[test]
fn a_census_that_loses_its_reservation_preserves_the_new_marker() {
    let census = Census::new("exit 2").expect("census commands");
    let root = census.root.path();
    executable(
        &root.join("first"),
        "#!/bin/sh\ncat >/dev/null\necho replacement >target/census/running\ncat first.answers\n",
    )
    .expect("engine that changes the marker");
    let output = census.run().expect("comparison");
    let marker = root.join("target/census/running");
    assert!(marker.try_exists().expect("marker state"));
    assert_eq!(fs::read_to_string(marker).expect("marker"), "replacement\n");
    assert_eq!(output.status.code(), Some(1));
    assert!(
        diagnostic(&output)
            .expect("error")
            .contains("target/census/running")
    );
    let report = root.join("target/census/conformance-run.md");
    assert_eq!(
        fs::read_to_string(report).expect("report"),
        "Census incomplete.\n"
    );
}

#[test]
fn a_census_stops_until_recovery_releases_the_directory() -> io::Result<()> {
    let census = Census::new("exit 2")?;
    let directory = census.root.path().join("target/census");
    let recovery = directory.join("recovering");
    write::directory(&recovery)?;
    let report = directory.join("conformance-run.md");
    write::file(&report, b"interrupted")?;

    let refused = census.run()?;
    ensure_eq!(refused.status.code(), Some(1));
    ensure!(diagnostic(&refused)?.contains("target/census/recovering"));
    ensure_eq!(fs::read(&report)?, b"interrupted");
    ensure!(!directory.join("running").try_exists()?);
    ensure!(!directory.join("kinds").try_exists()?);

    write::remove_directory_tree(&recovery)?;
    let retried = census.run()?;
    ensure!(diagnostic(&retried)?.contains("First and Second differ on 14 requests"));
    Ok(())
}

#[test]
fn a_second_census_cannot_overwrite_an_active_run() {
    let census = Census::new("exit 2").expect("census commands");
    let directory = census.root.path().join("target/census");
    let marker = directory.join("running");
    for run in ["first", "second"] {
        let output = census.run().expect("short census");
        assert_eq!(output.status.code(), Some(1), "{run}");
        assert!(!marker.try_exists().expect("marker state"));
    }
    let record = directory.join("conformance-run.md");
    let answers = directory.join("kind01.second.raw");
    write::file(&marker, b"another run").expect("active census");
    write::file(&record, b"in progress").expect("active report");
    write::file(&answers, b"collecting").expect("active answers");
    let rejected = census.run().expect("overlapping census");
    assert_eq!(rejected.status.code(), Some(1));
    assert_eq!(fs::read(&record).expect("report"), b"in progress");
    assert_eq!(fs::read(&answers).expect("answers"), b"collecting");
    assert_eq!(fs::read(&marker).expect("marker"), b"another run");
    assert!(
        diagnostic(&rejected)
            .expect("reason")
            .contains("target/census/running")
    );
}

#[test]
fn selected_census_respects_an_interrupted_comparison_and_its_recovery() {
    let fixture = write::Scratch::empty("selected-recovery").expect("empty fixture");
    let selected = fixture.path().join("target/census/selected/haskell");
    let marker = selected.join("running");
    let recovery = selected.join("recovering");
    write::directory(&recovery).expect("reserve Haskell for recovery");
    let run = || {
        command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
            .current_dir(fixture.path())
            .args(["census-engine", "haskell", "kind01", "./missing-probe"])
            .output()
            .expect("selected census")
    };
    let blocked = run();
    assert_eq!(blocked.status.code(), Some(1));
    assert!(
        diagnostic(&blocked)
            .expect("reason")
            .contains("target/census/selected/haskell/recovering")
    );
    assert!(!marker.try_exists().expect("marker state"));
    write::file(&marker, b"interrupted").expect("prior run");
    let occupied = run();
    assert_eq!(occupied.status.code(), Some(1));
    assert!(
        diagnostic(&occupied)
            .expect("reason")
            .contains("target/census/selected/haskell/running")
    );
    assert_eq!(fs::read(&marker).expect("marker intact"), b"interrupted");
}

#[test]
fn a_selected_comparison_requires_two_engines_and_preserves_the_full_capture() {
    let (code, message) = select_one_group().expect("one census group");
    assert_eq!(code, Some(1));
    assert!(message.contains("Haskell duplicates Rust"));
}

fn select_one_group() -> io::Result<(Option<i32>, String)> {
    let scratch = write::Scratch::empty("one-census-engine")?;
    let root = scratch.path();
    let bin = root.join("bin");
    let target = root.join("target");
    let full = target.join("census/kind01.requests.ndjson");
    for path in [
        &bin,
        &target.join("census"),
        &target.join("debug"),
        &target.join("haskell"),
    ] {
        write::directory(path)?;
    }
    write::file(&full, b"full corpus\n")?;
    executable(
        &bin.join("just"),
        "#!/bin/sh\ntest \"$1\" = haskell-build\n",
    )?;
    executable(
        &root.join("probe"),
        "#!/bin/sh\nset -eu\ncase $1 in\n\
        kinds) printf 'kind%02d\\n' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 ;;\n\
        generate) cat requests ;;\n*) exit 2 ;;\nesac\n",
    )?;
    let requests = envelope("a", "request", "{}");
    let responses = envelope("a", "response", r#"{"advance":1}"#);
    write::file(&root.join("requests"), requests.as_bytes())?;
    write::file(&root.join("answers"), responses.as_bytes())?;
    let script = "#!/bin/sh\ncat > /dev/null\ncat answers\n";
    let peer = target.join("haskell/jlreq-engine-haskell");
    executable(&target.join("debug/jlreq-sample-engine"), script)?;
    executable(&peer, script)?;
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(
        &environment("PATH").unwrap_or_default(),
    )))
    .map_err(io::Error::other)?;
    let run = |kind: &str| {
        command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
            .current_dir(root)
            .env("PATH", &path)
            .args(["census-engine", "haskell", kind, "./probe"])
            .output()
    };
    let duplicate = run("kind01")?;
    executable(&peer, "#!/bin/sh\nset -eu\ncat > /dev/null\ncat answers\n")?;
    ensure_eq!(run("absent")?.status.code(), Some(1));
    let result = run("kind01")?;
    ensure!(result.status.success(), "{}", diagnostic(&result)?);
    let selected = target.join("census/selected/haskell");
    ensure_eq!(
        fs::read_to_string(selected.join("kind01.requests.ndjson"))?,
        requests
    );
    for label in ["rust", "haskell"] {
        ensure_eq!(
            fs::read_to_string(selected.join(format!("kind01.{label}.raw")))?,
            responses
        );
    }
    ensure_eq!(fs::read_to_string(full)?, "full corpus\n");
    Ok((duplicate.status.code(), diagnostic(&duplicate)?))
}

#[test]
fn a_copied_engine_cannot_supply_two_census_labels() -> io::Result<()> {
    let census = Census::new("exit 2")?;
    let root = census.root.path();
    let first = fs::read_to_string(root.join("first"))?;
    executable(&root.join("second"), &first)?;
    let output = census.run()?;
    let said = diagnostic(&output)?;
    ensure_eq!(output.status.code(), Some(1));
    ensure!(said.contains("Second duplicates First"), "{said}");
    ensure!(
        !root
            .join("target/census/kind01.requests.ndjson")
            .try_exists()?
    );
    Ok(())
}

#[test]
fn matching_counts_and_identical_answers_cannot_hide_a_duplicate_id() -> io::Result<()> {
    let census = Census::new("exit 2")?;
    let requests = [
        envelope("a", "request", "{}"),
        envelope("b", "request", "{}"),
    ]
    .concat();
    let answer = envelope("a", "response", r#"{"lines":[]}"#);
    let duplicate = answer.repeat(2);
    let root = census.root.path();
    write::file(&root.join("requests"), requests.as_bytes())?;
    write::file(&root.join("first.answers"), duplicate.as_bytes())?;
    write::file(&root.join("second.answers"), duplicate.as_bytes())?;
    let output = census.run()?;
    let said = diagnostic(&output)?;
    ensure!(!output.status.success());
    ensure!(said.contains("duplicate response ID a"), "{said}");
    ensure!(!said.contains("differs between"), "{said}");

    let valid = [envelope("b", "response", "{}"), answer].concat();
    write::file(&root.join("first.answers"), valid.as_bytes())?;
    let second = census.run()?;
    let second_error = diagnostic(&second)?;
    ensure!(!second.status.success());
    ensure!(
        second_error.contains("kind01.second.raw")
            && second_error.contains("duplicate response ID a"),
        "{second_error}"
    );
    Ok(())
}

#[test]
fn a_difference_keeps_the_actual_diff_and_fails_the_census() -> io::Result<()> {
    let census = Census::new("exec /usr/bin/diff \"$@\"")?;
    let output = census.run()?;
    let said = diagnostic(&output)?;
    ensure_eq!(output.status.code(), Some(1), "{said}");
    ensure!(said.contains("differs between First and Second"), "{said}");
    let difference = fs::read_to_string(
        census
            .root
            .path()
            .join("target/census/kind01.first-second.diff"),
    )?;
    ensure!(difference.contains("{\"advance\":1}"), "{difference}");
    ensure!(difference.contains("{\"advance\":2}"), "{difference}");
    Ok(())
}

#[test]
fn the_census_reports_the_first_field_without_an_external_diff_tool() -> io::Result<()> {
    for tool in ["exit 0", "echo failed >&2; exit 2"] {
        let census = Census::new(tool)?;
        let output = census.run()?;
        let said = diagnostic(&output)?;
        ensure_eq!(output.status.code(), Some(1), "{said}");
        let path = census
            .root
            .path()
            .join("target/census/kind01.first-second.diff");
        ensure!(fs::read_to_string(path)?.contains("a $.response.advance"));
    }
    Ok(())
}

#[test]
fn only_the_pairs_with_a_changed_engine_contribute_to_the_totals() {
    let census = Census::new("exit 2").expect("census commands");
    let root = census.root.path();
    let request = |id| envelope(id, "request", "{}");
    let answer = |id, width| envelope(id, "response", &format!(r#"{{"width":{width}}}"#));
    let first = answer("a", 1);
    let second = answer("b", 2);
    let changed = [answer("b", 5), answer("a", 4)].concat();
    for (name, text) in [
        ("requests", [request("a"), request("b")].concat()),
        ("first.answers", format!("{first}{second}")),
        ("second.answers", format!("{second}{first}")),
        ("third.answers", changed),
        (
            "engines.txt",
            "a First=./first\nb Second=./second\nc Third=./third engine\n".to_owned(),
        ),
    ] {
        write::file(&root.join(name), text.as_bytes()).expect("census input");
    }
    executable(
        &root.join("third engine"),
        "#!/bin/sh\ncat >/dev/null\ncat third.answers\n",
    )
    .expect("third engine");
    let output = command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
        .args([
            "census-all",
            "./probe",
            "committed.md",
            "--engines",
            "engines.txt",
        ])
        .current_dir(root)
        .env("PATH", &census.path)
        .output()
        .expect("full census");
    let report =
        fs::read_to_string(root.join("target/census/conformance-run.md")).expect("run report");
    assert_eq!(output.status.code(), Some(1));
    assert!(report.contains("First ↔ Second | First ↔ Third | Second ↔ Third"));
    assert_eq!(report.matches("| 2 | 0 | 2 | 2 |").count(), 14);
    assert!(report.ends_with("| **Total** | **28** | **0** | **28** | **28** |\n"));
}
