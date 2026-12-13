// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! End-to-end verification of the bundled engine-neutral suite.

use std::{
    borrow::Cow,
    fs, io,
    path::PathBuf,
    process::{Command, Output},
};

mod common;

use common::parse_json;

fn temporary_suite(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "jlreq-conformance-{label}-{}.ndjson",
        std::process::id()
    ))
}

fn output_with_stdin(mut command: Command, label: &str, input: &[u8]) -> io::Result<Output> {
    let path = temporary_suite(label);
    fs::write(&path, input)?;
    let file = fs::File::open(&path)?;
    let output = command.stdin(file).output();
    let cleanup = fs::remove_file(path);
    match (output, cleanup) {
        (Ok(output), Ok(())) => Ok(output),
        (Err(error), _) | (_, Err(error)) => Err(error),
    }
}

fn utf8(bytes: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(error) => Cow::Owned(format!("invalid UTF-8 output: {error}")),
    }
}

fn wire_engine() -> Command {
    match std::env::var_os("JLREQ_TEST_ENGINE") {
        Some(path) => Command::new(path),
        None => Command::new(env!("CARGO_BIN_EXE_jlreq-sample-engine")),
    }
}

#[test]
fn wire_skips_only_json_whitespace() {
    let blank = output_with_stdin(wire_engine(), "blank", b"\n \t\r\n\t \r")
        .expect("the engine reads the blank lines");
    assert_eq!(blank.status.code(), Some(0), "{}", utf8(&blank.stderr));
    assert!(blank.stdout.is_empty());
    for whitespace in ["\u{3000}", "\u{c}", "\u{b}", "\u{a0}", "\u{2028}"] {
        let line = format!("{whitespace}\n");
        let output = output_with_stdin(wire_engine(), "non-json-space", line.as_bytes())
            .expect("the engine reads the non-JSON line");
        assert_eq!(output.status.code(), Some(2), "accepted {whitespace:?}");
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn validator_reports_ideographic_space_as_invalid_json() {
    let mut validator = Command::new(env!("CARGO_BIN_EXE_jlreq-conformance"));
    validator.arg("validate");
    let output = output_with_stdin(validator, "ideographic-space", "\u{3000}\n".as_bytes())
        .expect("the validator reads the line");
    assert_eq!(output.status.code(), Some(2));
    assert!(utf8(&output.stderr).contains("line 1: invalid JSON"));
}

#[test]
fn sample_engine_matches_the_builtin_black_box_suite() {
    let status = Command::new(env!("CARGO_BIN_EXE_jlreq-conformance"))
        .args(["run", env!("CARGO_BIN_EXE_jlreq-sample-engine")])
        .status()
        .expect("the conformance runner starts the sample engine");
    assert!(status.success(), "built-in suite differed: {status}");
}

#[test]
fn builtin_suite_publishes_the_single_character_flush_ruby_reading() {
    let case = include_str!("../suite.ndjson")
        .lines()
        .map(|line| parse_json(line).expect("suite case is JSON"))
        .find(|case| case["id"] == "3.3.6/group-ruby-single-character-flush-start-aligned")
        .expect("the published single-character flush reading has a black-box case");

    assert_eq!(case["expected"]["lines"][0]["attachments"][0]["inline"], 0);
}

#[test]
fn sample_engine_reports_builder_input_errors_with_exit_two() {
    let request = r#"{"protocol":"jlreq.conformance/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"missing-tab-stop","request":{"source":"A\tB","size":{"inline":1000,"block":1000},"frame":"proportional","clusters":[{"range":[0,1],"advance":500},{"range":[1,2],"advance":500},{"range":[2,3],"advance":500}],"line_extent":5000}}"#;
    let invalid_optional = r#"{"protocol":"jlreq.conformance/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"wrong-writing-mode","request":{"source":"a","size":{"inline":1000,"block":1000},"frame":"full-em","clusters":[{"range":[0,1],"advance":500}],"line_extent":1000,"writing_mode":false}}"#;
    for (input, diagnostic) in [
        (request, "input.insufficient-tab-stops"),
        (invalid_optional, "writing_mode must be a string"),
    ] {
        let command = Command::new(env!("CARGO_BIN_EXE_jlreq-sample-engine"));
        let output = output_with_stdin(command, "builder-error", format!("{input}\n").as_bytes())
            .expect("the sample engine runs");

        assert_eq!(output.status.code(), Some(2));
        assert!(
            utf8(&output.stderr).contains(diagnostic),
            "stderr carries the stable input error"
        );
    }
}

#[test]
fn sample_engine_rejects_an_oversize_input_line() {
    let oversized = vec![b' '; 1024 * 1024 + 1];
    let command = Command::new(env!("CARGO_BIN_EXE_jlreq-sample-engine"));
    let output =
        output_with_stdin(command, "oversize", &oversized).expect("the sample engine runs");

    assert_eq!(output.status.code(), Some(2));
    assert!(utf8(&output.stderr).contains("input message exceeds the 1048576 byte line limit"));
}

#[test]
fn runner_returns_one_when_an_engine_differs() {
    let mut case: serde_json::Value = parse_json(
        include_str!("../suite.ndjson")
            .lines()
            .next()
            .expect("the built-in suite has a first case"),
    )
    .expect("the first built-in case is JSON");
    case["expected"]["lines"][0]["inline_extent"] = serde_json::Value::from(3999);

    let path = temporary_suite("mismatch");
    fs::write(&path, format!("{case}\n")).expect("the mismatching suite is written");
    let output = Command::new(env!("CARGO_BIN_EXE_jlreq-conformance"))
        .args([
            "run",
            env!("CARGO_BIN_EXE_jlreq-sample-engine"),
            path.to_str().expect("the temporary path is UTF-8"),
        ])
        .output()
        .expect("the conformance runner starts");
    let _removed = fs::remove_file(path);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        utf8(&output.stderr).contains("1 conformance case(s) differed"),
        "stderr reports the mismatch count"
    );
}

#[test]
fn validator_returns_two_for_a_protocol_error() {
    let path = temporary_suite("invalid");
    let mixed_bodies = r#"{"protocol":"jlreq.conformance/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"mixed-bodies","request":{"source":"a","size":{"inline":1000,"block":1000},"frame":"full-em","clusters":[{"range":[0,1],"advance":500}],"line_extent":1000},"response":null}"#;
    for (input, diagnostic) in [
        ("{}", "protocol is required and must be a string"),
        (mixed_bodies, "exactly one of request or response"),
    ] {
        fs::write(&path, format!("{input}\n")).expect("the invalid suite is written");
        let output = Command::new(env!("CARGO_BIN_EXE_jlreq-conformance"))
            .args([
                "validate",
                path.to_str().expect("the temporary path is UTF-8"),
            ])
            .output()
            .expect("the conformance validator starts");
        let _removed = fs::remove_file(&path);

        assert_eq!(output.status.code(), Some(2));
        assert!(
            utf8(&output.stderr).contains(diagnostic),
            "stderr reports the protocol error"
        );
    }
}

#[test]
fn cli_help_version_and_stdin_contract_are_executable() {
    let help = Command::new(env!("CARGO_BIN_EXE_jlreq-conformance"))
        .arg("--help")
        .output()
        .expect("help command starts");
    assert_eq!(help.status.code(), Some(0));
    let help = utf8(&help.stdout);
    for option in [
        "--verbose",
        "--timeout-seconds",
        "--max-message-bytes",
        "--max-suite-bytes",
        "--max-cases",
    ] {
        assert!(help.contains(option), "help documents {option}");
    }

    let version = Command::new(env!("CARGO_BIN_EXE_jlreq-conformance"))
        .arg("--version")
        .output()
        .expect("version command starts");
    assert_eq!(version.status.code(), Some(0));
    assert_eq!(utf8(&version.stdout).trim(), "jlreq-conformance 0.1.0");

    let mut request: serde_json::Value = parse_json(
        include_str!("../suite.ndjson")
            .lines()
            .next()
            .expect("built-in suite has a case"),
    )
    .expect("built-in case JSON");
    let object = request.as_object_mut().expect("case object");
    object.remove("rules");
    object.remove("expected");

    let mut command = Command::new(env!("CARGO_BIN_EXE_jlreq-conformance"));
    command.arg("validate");
    let output = output_with_stdin(command, "validate-stdin", format!("{request}\n").as_bytes())
        .expect("stdin validator runs");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert!(utf8(&output.stderr).contains("validated 1 message(s)"));
}
