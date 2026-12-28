// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cross-platform subprocess transport regressions.

use std::{
    env, fs,
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::PathBuf,
    process::Output,
    str,
};

use serde_json::{Value, json};

mod child_process;
mod common;
mod fixture_process;

use common::parse_json;

const MODE_ENV: &str = "JLREQ_SYNTHETIC_ENGINE_MODE";
const PROTOCOL: &str = "jlreq.conformance.paragraph/1";
const SPEC: &str = "jlreq-2020-08-11+unicode-17.0.0";
const LARGE_ID_BYTES: usize = 71_680;
const WRITE_BEFORE_READ_RESPONSES: usize = 2_000;
const OVERSIZE_MESSAGE_BYTES: usize = 1_048_577;
const STDERR_FLOOD_BYTES: usize = 2_097_152;
const MAX_RETAINED_STDERR_BYTES: usize = 1_052_672;

fn main() -> io::Result<()> {
    #[expect(
        clippy::disallowed_methods,
        reason = "The transport entry point selects its child or test role at startup."
    )]
    let role = env::var(MODE_ENV);
    match role {
        Ok(mode) => synthetic_engine(&mode),
        Err(env::VarError::NotPresent) => transport_regressions(),
        Err(error) => Err(invalid_data(error)),
    }
}

fn transport_regressions() -> io::Result<()> {
    let pair = suite(2, None);
    assert_success("unordered", &pair)?;
    assert_success("normal-limit", &suite(1, None))?;

    let large_id = "i".repeat(LARGE_ID_BYTES);
    assert_success("normal", &suite(1, Some(&large_id)))?;

    let many = suite(WRITE_BEFORE_READ_RESPONSES, None);
    assert_success("normal", &many)?;
    assert_success("write-before-read", &many)?;
    assert_success("stderr-flood", &pair)?;

    assert_protocol_error("duplicate", &pair, "duplicate response id")?;
    assert_protocol_error("duplicate-key", &suite(1, None), "appears more than once")?;
    assert_protocol_error("unknown", &pair, "unknown response id")?;
    assert_protocol_error("missing", &pair, "omitted 1 response(s): case-000001")?;
    assert_protocol_error(
        "extra-response",
        &suite(1, None),
        "engine stdout exceeds the 1 response limit",
    )?;
    assert_protocol_error(
        "huge-line",
        &pair,
        "engine stdout message exceeds the 1048576 byte line limit",
    )?;
    assert_protocol_error("midway-stop", &many, "engine")?;
    assert_protocol_error("invalid-utf8", &pair, "engine line 1 is not UTF-8")?;
    assert_protocol_error("ideographic-space", &pair, "engine line 1: invalid JSON")?;
    assert_protocol_error("truncated-response", &pair, "engine line 2: invalid JSON")?;
    assert_protocol_error("malformed-live", &pair, "engine line 1: invalid JSON")?;
    assert_protocol_error("complete-then-fail", &pair, "engine exited with")?;
    assert_protocol_error("invalid-stderr", &pair, r"engine stderr: \xff\x00")?;

    assert_protocol_error("stall", &pair, "made no stdin/stdout progress for 1 second")?;
    assert_protocol_error(
        "partial-stall",
        &pair,
        "made no stdin/stdout progress for 1 second",
    )?;

    let flood = run("stderr-flood-fail", &pair)?;
    let flood_stderr = stderr(&flood)?;
    require(
        flood.status.code() == Some(2),
        format!("unexpected runner status: {flood_stderr}"),
    )?;
    require(
        flood_stderr.contains("[discarded "),
        "runner did not report discarded stderr",
    )?;
    require(
        flood.stderr.len() <= MAX_RETAINED_STDERR_BYTES,
        "stderr retention exceeded its bound",
    )?;
    Ok(())
}

fn assert_success(mode: &str, contents: &str) -> io::Result<()> {
    let output = run(mode, contents)?;
    require(
        output.status.code() == Some(0),
        format!("unexpected runner status: {}", stderr(&output)?),
    )
}

fn assert_protocol_error(mode: &str, contents: &str, expected: &str) -> io::Result<()> {
    let output = run(mode, contents)?;
    let output_stderr = stderr(&output)?;
    require(
        output.status.code() == Some(2),
        format!("unexpected runner status: {output_stderr}"),
    )?;
    require(
        output_stderr.contains(expected),
        format!("expected {expected:?} in {output_stderr:?}"),
    )
}

fn run(mode: &str, contents: &str) -> io::Result<Output> {
    let path = temporary_suite(mode);
    #[expect(
        clippy::disallowed_methods,
        reason = "The transport fixture supplies its synthetic suite to the runner as a temporary file."
    )]
    fs::write(&path, contents)?;
    let executable = env::current_exe()?;
    let mut command = fixture_process::conformance();
    command.args(["--timeout-seconds", "1"]).env(MODE_ENV, mode);
    if matches!(mode, "extra-response" | "normal-limit") {
        command.args(["--max-cases", "1"]);
    }
    command.arg("run").arg(executable).arg(&path);
    let output = command.output();
    let removed = fixture_process::remove_suite(&path);
    match (output, removed) {
        (Ok(output), Ok(())) => Ok(output),
        (Err(error), _) | (Ok(_), Err(error)) => Err(error),
    }
}

fn temporary_suite(label: &str) -> PathBuf {
    env::temp_dir().join(format!(
        "jlreq-transport-{label}-{}.ndjson",
        std::process::id()
    ))
}

fn stderr(output: &Output) -> io::Result<&str> {
    str::from_utf8(&output.stderr).map_err(invalid_data)
}

fn suite(count: usize, first_id: Option<&str>) -> String {
    let mut suite = String::new();
    for index in 0..count {
        let id = first_id
            .filter(|_| index == 0)
            .map_or_else(|| format!("case-{index:06}"), str::to_owned);
        let case = json!({
            "protocol": PROTOCOL,
            "spec": SPEC,
            "id": id,
            "rules": ["synthetic-transport"],
            "request": {
                "source": "A",
                "size": {"inline": 1000, "block": 1000},
                "frame": "proportional",
                "clusters": [{"range": [0, 1], "advance": 500}],
                "line_extent": 1000
            },
            "expected": empty_layout()
        });
        suite.push_str(&case.to_string());
        suite.push('\n');
    }
    suite
}

fn synthetic_engine(mode: &str) -> io::Result<()> {
    match mode {
        "write-before-read" => {
            let stdout = io::stdout();
            let mut output = BufWriter::new(stdout.lock());
            for index in 0..WRITE_BEFORE_READ_RESPONSES {
                write_response(&mut output, &format!("case-{index:06}"))?;
            }
            output.flush()?;
            io::copy(&mut io::stdin().lock(), &mut io::sink())?;
            Ok(())
        },
        "stall" => loop {
            std::thread::park();
        },
        "invalid-utf8" | "ideographic-space" | "truncated-response" | "malformed-live"
        | "partial-stall" => malformed_stdout(mode),
        "complete-then-fail" | "invalid-stderr" => {
            respond_to_input(ResponsePlan::Normal)?;
            if mode == "invalid-stderr" {
                io::stderr().lock().write_all(b"\xff\x00")?;
            }
            Err(invalid_data("synthetic failure after complete responses"))
        },
        "huge-line" => {
            let mut ignored = String::new();
            let stdin = io::stdin();
            let mut input = BufReader::new(stdin.lock());
            input.read_line(&mut ignored)?;
            drop(input);
            let stdout = io::stdout();
            stdout.lock().write_all(&vec![b'x'; OVERSIZE_MESSAGE_BYTES])
        },
        "stderr-flood" | "stderr-flood-fail" => {
            io::stderr()
                .lock()
                .write_all(&vec![b'x'; STDERR_FLOOD_BYTES])?;
            if mode == "stderr-flood-fail" {
                return Err(invalid_data("synthetic engine failure"));
            }
            respond_to_input(ResponsePlan::Normal)
        },
        "midway-stop" => {
            let mut line = String::new();
            io::stdin().lock().read_line(&mut line)?;
            Err(invalid_data("synthetic engine stopped midway"))
        },
        "unordered" => respond_to_input(ResponsePlan::Reverse),
        "duplicate" => respond_to_input(ResponsePlan::DuplicateFirst),
        "duplicate-key" => {
            let mut line = String::new();
            io::stdin().lock().read_line(&mut line)?;
            writeln!(
                io::stdout().lock(),
                r#"{{"protocol":"{PROTOCOL}","spec":"{SPEC}","id":"case-000000","id":"case-000000","response":{{"lines":[],"diagnostics":[]}}}}"#
            )
        },
        "missing" => respond_to_input(ResponsePlan::OmitLast),
        "unknown" => {
            let mut line = String::new();
            io::stdin().lock().read_line(&mut line)?;
            write_response(&mut io::stdout().lock(), "unknown-case")
        },
        "extra-response" => {
            let mut line = String::new();
            io::stdin().lock().read_line(&mut line)?;
            let mut output = io::stdout().lock();
            write_response(&mut output, "case-000000")?;
            write_response(&mut output, "unknown-case")
        },
        "normal" | "normal-limit" => respond_to_input(ResponsePlan::Normal),
        other => Err(invalid_data(format!(
            "unknown synthetic engine mode {other:?}"
        ))),
    }
}

fn malformed_stdout(mode: &str) -> io::Result<()> {
    io::copy(&mut io::stdin().lock(), &mut io::sink())?;
    let mut output = io::stdout().lock();
    if mode == "truncated-response" {
        write_response(&mut output, "case-000000")?;
    }
    let bytes: &[u8] = match mode {
        "invalid-utf8" => b"\xff\n",
        "ideographic-space" => "\u{3000}\n".as_bytes(),
        "malformed-live" => b"{\n",
        _ => b"{",
    };
    output.write_all(bytes)?;
    output.flush()?;
    if matches!(mode, "malformed-live" | "partial-stall") {
        loop {
            std::thread::park();
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResponsePlan {
    Normal,
    Reverse,
    DuplicateFirst,
    OmitLast,
}

fn respond_to_input(plan: ResponsePlan) -> io::Result<()> {
    let input = BufReader::new(io::stdin().lock());
    let mut ids = input
        .lines()
        .map(|line| {
            let value = parse_json(&line?).map_err(invalid_data)?;
            value
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| invalid_data("request has no string id"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    if plan == ResponsePlan::Reverse {
        ids.reverse();
    }
    if plan == ResponsePlan::OmitLast && ids.pop().is_none() {
        return Err(invalid_data("cannot omit a response from an empty suite"));
    }
    let stdout = io::stdout();
    let mut output = stdout.lock();
    for id in &ids {
        write_response(&mut output, id)?;
    }
    if plan == ResponsePlan::DuplicateFirst {
        let first = ids
            .first()
            .ok_or_else(|| invalid_data("cannot duplicate a response from an empty suite"))?;
        write_response(&mut output, first)?;
    }
    Ok(())
}

fn write_response(output: &mut dyn Write, id: &str) -> io::Result<()> {
    serde_json::to_writer(
        &mut *output,
        &json!({
            "protocol": PROTOCOL,
            "spec": SPEC,
            "id": id,
            "response": empty_layout()
        }),
    )
    .map_err(io::Error::other)?;
    output.write_all(b"\n")?;
    output.flush()
}

fn empty_layout() -> Value {
    json!({"lines": [], "diagnostics": []})
}

fn invalid_data(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

fn require(condition: bool, message: impl std::fmt::Display) -> io::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(invalid_data(message))
    }
}
