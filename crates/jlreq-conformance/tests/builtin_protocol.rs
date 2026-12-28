// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! End-to-end verification of the bundled engine-neutral suite.

use std::{
    borrow::Cow,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Output},
};

mod child_process;
mod common;
mod fixture_process;
mod measurements;
mod published;

use fixture_process::conformance;

use common::parse_json;
use serde_json::{Value, json};

fn temporary_suite(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "jlreq-conformance-{label}-{}-{:?}.ndjson",
        std::process::id(),
        std::thread::current().id()
    ))
}

fn with_suite<T>(
    label: &str,
    input: &[u8],
    run: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    let path = temporary_suite(label);
    let mut file = fs::File::create_new(&path)?;
    let written = file.write_all(input);
    drop(file);
    let output = written.and_then(|()| run(&path));
    let cleanup = fixture_process::remove_suite(&path);
    match (output, cleanup) {
        (Ok(output), Ok(())) => Ok(output),
        (Err(error), _) | (_, Err(error)) => Err(error),
    }
}

fn output_with_stdin(mut command: Command, label: &str, input: &[u8]) -> io::Result<Output> {
    with_suite(label, input, |path| {
        command.stdin(fs::File::open(path)?).output()
    })
}

fn sample_engine() -> Command {
    fixture_process::executable(Path::new(env!("CARGO_BIN_EXE_jlreq-sample-engine")))
}

fn utf8(bytes: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(error) => Cow::Owned(format!("invalid UTF-8 output: {error}")),
    }
}

fn wire_engine() -> Command {
    match option_env!("JLREQ_TEST_ENGINE") {
        Some(path) => fixture_process::executable(Path::new(path)),
        None => sample_engine(),
    }
}

/// Mono and group ruby center the reading, while phonetic jukugo can use space on one side.
#[test]
fn wire_skips_only_json_whitespace() {
    let blank = output_with_stdin(wire_engine(), "blank", b"\n \t\r\n\t \r")
        .expect("the engine reads the blank lines");
    assert_eq!(blank.status.code(), Some(0), "{}", utf8(&blank.stderr));
    assert_eq!(blank.stdout, Vec::<u8>::new());
    for whitespace in ["\u{3000}", "\u{c}", "\u{b}", "\u{a0}", "\u{2028}"] {
        let line = format!("{whitespace}\n");
        let output = output_with_stdin(wire_engine(), "non-json-space", line.as_bytes())
            .expect("the engine reads the non-JSON line");
        assert_eq!(output.status.code(), Some(2), "accepted {whitespace:?}");
        assert_eq!(output.stdout, Vec::<u8>::new());
        assert_ne!(output.stderr, Vec::<u8>::new());
    }
}

fn empty_request(id: &[u8]) -> Vec<u8> {
    [
        br#"{"protocol":"jlreq.conformance.paragraph/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":""#,
        id,
        br#"","request":{"source":"","size":{"inline":1000,"block":1000},"frame":"full-em","clusters":[],"line_extent":1000}}"#,
        b"\n",
    ]
    .concat()
}

#[test]
fn wire_rejects_invalid_utf8_in_the_id_and_preserves_earlier_responses() {
    let first = empty_request("日\u{fffd}".as_bytes());
    let prefix = output_with_stdin(wire_engine(), "prefix", &first).expect("the engine runs");
    assert_eq!(prefix.status.code(), Some(0), "{}", utf8(&prefix.stderr));
    let response = parse_json(&utf8(&prefix.stdout)).expect("one valid response");
    assert_eq!(response["id"], "日\u{fffd}");
    let malformed: &[&[u8]] = &[
        b"\xff",
        b"\x80",
        b"\xc0\xaf",
        b"\xe3\x81",
        b"\xed\xa0\x80",
        b"\xf4\x90\x80\x80",
    ];
    for id in malformed {
        let bad = empty_request(id);
        let input = [first.as_slice(), b" \r\n", &bad, &empty_request(b"after")].concat();
        let output = output_with_stdin(wire_engine(), "invalid-utf8", &input)
            .expect("the engine reads the stream");
        assert_eq!(output.status.code(), Some(2), "accepted {id:x?}");
        assert_eq!(
            output.stdout, prefix.stdout,
            "wrong response prefix for {id:x?}"
        );
        assert_eq!(utf8(&output.stderr), "jlreq: line 3: input is not UTF-8\n");
    }
}

fn paragraph_message(id: &str, field: &str, body: &Value) -> Value {
    json!({
        "protocol": "jlreq.conformance.paragraph/1",
        "spec": "jlreq-2020-08-11+unicode-17.0.0",
        "id": id,
        (field): body,
    })
}

fn wire_layout(id: &str, request: &Value) -> io::Result<Value> {
    let mut responses = wire_layouts(id, std::slice::from_ref(request))?;
    responses
        .pop()
        .ok_or_else(|| io::Error::other("missing response"))
}

/// The responses of one engine process, in the order of the requests.
fn wire_layouts(id: &str, requests: &[Value]) -> io::Result<Vec<Value>> {
    let mut messages = Vec::new();
    for request in requests {
        writeln!(messages, "{}", paragraph_message(id, "request", request))?;
    }
    let output = output_with_stdin(wire_engine(), id, &messages)?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(io::Error::other(format!(
            "{id}: {}: {}",
            output.status,
            utf8(&output.stderr)
        )));
    }
    wire_responses(id, requests.len(), &output.stdout)
}

fn wire_responses(id: &str, expected: usize, bytes: &[u8]) -> io::Result<Vec<Value>> {
    let mut canonical = Vec::new();
    let mut responses = Vec::new();
    for line in utf8(bytes).lines() {
        let envelope = parse_json(line)?;
        writeln!(canonical, "{envelope}")?;
        if envelope.get("id").and_then(Value::as_str) != Some(id) {
            return Err(io::Error::other(format!(
                "response for {id} has the wrong id"
            )));
        }
        let response = envelope
            .get("response")
            .ok_or_else(|| io::Error::other(format!("{id} lacks a response")))?;
        responses.push(response.clone());
    }
    if bytes != canonical {
        return Err(io::Error::other(format!(
            "{id} has noncanonical response bytes"
        )));
    }
    if responses.len() != expected {
        return Err(io::Error::other(format!("{id} lacks a response")));
    }
    Ok(responses)
}

#[test]
fn wire_exchanges_reject_an_extra_envelope_without_a_response() {
    let id = "center-suffix";
    let missing = json!({"id": id});
    let reply = paragraph_message(id, "response", &json!({"lines": []}));
    for (expected, output) in [
        (1, format!("{missing}\n{reply}\n")),
        (2, format!("{reply}\n{missing}\n{reply}\n")),
    ] {
        let error = wire_responses(id, expected, output.as_bytes())
            .expect_err("an extra envelope needs a response");
        assert_eq!(error.to_string(), format!("{id} lacks a response"));
    }
}

fn center_request(first: &str, mode: &str, measure: u32, terminal: u32) -> Value {
    let line_end = first.len();
    let source = format!("{first}X");
    let mut text = source.char_indices();
    let mut clusters = Vec::new();
    while let Some((start, ch)) = text.next() {
        let end = text.offset();
        let advance = match ch {
            '\t' => 123,
            _ if end == line_end => terminal,
            _ => 1000,
        };
        clusters.push(json!({"range": [start, end], "advance": advance}));
    }
    json!({
        "source": source, "size": {"inline": 1000, "block": 1000}, "frame": "full-em",
        "clusters": clusters, "line_extent": measure, "writing_mode": mode,
        "tab_stops": [
            {"position": 4000, "alignment": "character", "character": "う"},
            {"position": 8000, "alignment": "center"},
        ],
        "alignment": "justify", "breaks": [{"offset": line_end, "kind": "mandatory"}],
    })
}

#[test]
fn wire_center_tab_justifies_the_field_without_moving_the_earlier_marker() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (measure, terminal, origin) in [
            (10000, 1000, 6001),
            (10000, 1001, 6001),
            (10500, 1000, 6000),
        ] {
            let request = center_request("あ\tいうえ\tおか", mode, measure, terminal);
            let response = wire_layout("center-suffix", &request).expect("centered field");
            let line = &response["lines"][0];
            let clusters = &line["clusters"];
            assert_eq!(line["inline_extent"], measure, "{mode} {terminal} {line}");
            assert_eq!(clusters[3]["inline"], 4000, "{mode} {measure} {terminal}");
            assert_eq!(clusters[6]["inline"], origin, "{mode} {measure} {terminal}");
            assert_eq!(
                clusters[7]["inline"],
                measure.checked_sub(terminal).expect("terminal fits")
            );
        }
    }
}

#[test]
fn wire_center_tab_uses_only_the_effective_prefix_and_keeps_the_strict_stop() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (first, leading, measure, expected, origin) in [
            (
                "あ\tいうえ\tお",
                json!({"alignment":"character","character":"う"}),
                8999,
                8999,
                7999,
            ),
            (
                "あ\tいうえ\tお",
                json!({"alignment":"character","character":"う"}),
                9000,
                8999,
                7999,
            ),
            (
                "あ\tいうえ\tお",
                json!({"alignment":"start"}),
                8999,
                8999,
                7999,
            ),
            (
                "あ\tい\tお",
                json!({"alignment":"character","character":"い"}),
                8999,
                8500,
                7500,
            ),
            ("あ\tいう\tお", json!({"alignment":"end"}), 8999, 8500, 7500),
            (
                "あ\tいうえ\tお",
                json!({"alignment":"center"}),
                8999,
                8500,
                7500,
            ),
            (
                "あ\tいうえ\tお",
                json!({"alignment":"end"}),
                8999,
                8999,
                7999,
            ),
            (
                "あ\tいうえかきく\tお",
                json!({"alignment":"center"}),
                8999,
                8999,
                7999,
            ),
        ] {
            let mut request = center_request(first, mode, measure, 1000);
            request["tab_stops"][0] = leading;
            request["tab_stops"][0]["position"] = json!(4000);
            let response =
                wire_layout("center-prefix", &request).expect("center with a short suffix");
            let line = &response["lines"][0];
            let clusters = line["clusters"].as_array().expect("first line");
            assert_eq!(line["inline_extent"], expected, "{mode} {request} {line}");
            assert_eq!(
                clusters.last().expect("terminal cluster")["inline"],
                origin,
                "{mode} {request}"
            );
            if request["tab_stops"][0]["character"] == "う" {
                assert_eq!(clusters[3]["inline"], 4000, "{mode} {request}");
            }
        }
    }
}

#[test]
fn wire_center_tab_wrap_preserves_the_attained_marker_and_resolves_the_next_field() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        let request = center_request("あ\tいうえ\tおかき", mode, 9499, 1000);
        let response = wire_layout("center-wrap", &request).expect("wrapped center field");
        let lines = response["lines"].as_array().expect("wrapped lines");
        assert_eq!(lines.len(), 3, "{mode} {response}");
        let first = &lines[0];
        let second = &lines[1];
        assert_eq!(first["range"], json!([0, 13]));
        assert_eq!(first["inline_extent"], 9499);
        assert_eq!(first["clusters"][3]["inline"], 4000, "{mode} {first}");
        assert_eq!(first["clusters"][4]["inline"], 8499);
        assert_eq!(second["range"], json!([13, 23]));
        assert_eq!(second["clusters"][0]["advance"], 0, "{mode} {second}");
        assert_eq!(second["clusters"][1]["inline"], 0);
        assert_eq!(second["inline_extent"], 8499);
        assert_eq!(lines[2]["range"], json!([23, 24]));
    }
}

#[test]
fn wire_center_tab_consumes_the_bounded_space_before_shifting_the_floor() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for remainder in ["leading", "trailing"] {
            let mut request = center_request("あ\tいうえ\t（ ）", mode, 9499, 1000);
            request["clusters"][7]["frame"] = json!("proportional");
            request["clusters"][7]["advance"] = json!(200);
            request["style"] = json!({
                "adjustment.expansion_order": "jis",
                "adjustment.remainder": remainder,
            });
            let response = wire_layout("center-bounded", &request).expect("bounded space");
            let line = &response["lines"][0];
            assert_eq!(line["inline_extent"], 9499, "{mode} {remainder} {line}");
            for (index, expected) in [0, 1000, 3000, 4000, 6499, 7499, 7499, 7999, 8499]
                .into_iter()
                .enumerate()
            {
                assert_eq!(
                    line["clusters"][index]["inline"], expected,
                    "{mode} {remainder} {index}"
                );
            }
        }
    }
}

#[test]
fn wire_center_tab_search_prices_the_resolved_width_after_reduction() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (measure, count, first_end, occupied) in [
            (8501, 3, 13, 8501),
            (8599, 3, 13, 8599),
            (8600, 2, 21, 8600),
            (8601, 2, 21, 8600),
            (8849, 2, 21, 8600),
            (8850, 2, 21, 8850),
        ] {
            let mut request = center_request("あ\tいうえ\t（ ）", mode, measure, 1000);
            request["clusters"][7]["frame"] = json!("proportional");
            request["clusters"][7]["advance"] = json!(200);
            request["style"] = json!({"adjustment.expansion_order": "jis"});
            let response = wire_layout("center-fitting", &request).expect("tabbed reduction");
            let lines = response["lines"].as_array().expect("lines");
            assert_eq!(lines.len(), count, "{mode} {measure} {response}");
            assert_eq!(lines[0]["range"], json!([0, first_end]));
            assert_eq!(lines[0]["inline_extent"], occupied, "{mode} {measure}");
            assert_eq!(lines[0]["clusters"][3]["inline"], 4000);
            assert_eq!(response["diagnostics"], json!([]));
        }
    }
}

fn group_request(mode: &str, cells: u16, reading: u32) -> Value {
    json!({
        "source": "日本", "frame": "full-em", "size": {"inline": 1000, "block": 1000},
        "clusters": [{"range": [0, 3], "advance": 1000}, {"range": [3, 6], "advance": 1000}],
        "line_extent": 8000, "writing_mode": mode,
        "style": {"ruby.overhang_indent": "prohibited"},
        "constructs": [
            {"kind": "jidori", "range": [0, 6], "cells": cells},
            {"kind": "ruby", "ruby_kind": "group", "range": [0, 6],
             "annotation": {
                 "source": "に", "size": {"inline": 500, "block": 500}, "frame": "full-em",
                 "clusters": [{"range": [0, 3], "advance": reading}]
             },
             "runs": [{"base": [0, 6], "annotation": [0, 3]}]},
        ],
    })
}

#[test]
fn wire_jidori_places_unused_room_after_the_whole_group_ruby() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (cells, width, tail) in [(2, 2000, 1000), (3, 3000, 2000), (5, 5000, 4000)] {
            let request = group_request(mode, cells, 1000);
            let response = wire_layout("intact-group", &request).expect("jidori with group ruby");
            let line = &response["lines"][0];
            let base = &line["clusters"];
            assert_eq!(line["inline_extent"], width, "{mode} {line}");
            assert_eq!(base[0]["inline"], 0);
            assert_eq!(base[1]["inline"], 1000, "{mode} {cells} {line}");
            assert_eq!(base[0]["advance"], 1000);
            assert_eq!(base[1]["advance"], tail);
            assert_eq!(line["attachments"][0]["inline"], 500);
            assert_eq!(line["attachments"][0]["construct"], 1);
        }
    }
}

#[test]
fn wire_jidori_includes_the_trailing_ruby_space_in_the_last_advance() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (cells, width) in [(2, 2500), (3, 3250), (5, 5250)] {
            let request = group_request(mode, cells, 2500);
            let response = wire_layout("wide-group", &request).expect("reading wider than base");
            let line = &response["lines"][0];
            let base = &line["clusters"];
            assert_eq!(line["inline_extent"], width, "{mode} {line}");
            assert_eq!(base[0]["inline"], 125);
            assert_eq!(base[0]["advance"], 1250);
            assert_eq!(base[1]["inline"], 1375);
            assert_eq!(base[1]["advance"], width - 1375, "{mode} {cells} {line}");
            assert_eq!(line["attachments"][0]["inline"], 0);
        }
    }
}

#[test]
fn wire_wide_group_reading_reuses_the_distributed_leading_share() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (remainder, first, second) in [("leading", 126, 1376), ("trailing", 125, 1375)] {
            let mut request = group_request(mode, 3, 2501);
            request["style"]["adjustment.remainder"] = json!(remainder);
            let response = wire_layout("odd-group", &request).expect("odd group surplus");
            let line = &response["lines"][0];
            let base = &line["clusters"];
            assert_eq!(line["inline_extent"], 3251);
            assert_eq!(base[0]["inline"], first);
            assert_eq!(base[1]["inline"], second);
            assert_eq!(
                line["attachments"][0]["inline"], 0,
                "{mode} {remainder} {line}"
            );
        }
    }
}

#[test]
fn wire_equal_base_ranges_keep_their_own_ruby_distributions() {
    for (a, b, first, second) in [
        (2501, 1000, 0, 751),
        (1000, 2501, 751, 0),
        (2501, 3000, 250, 126),
        (3000, 2501, 126, 250),
        (2501, 2501, 126, 126),
    ] {
        let mut request = group_request("horizontal-tb", 3, a);
        let other = group_request("horizontal-tb", 3, b);
        request["constructs"]
            .as_array_mut()
            .expect("constructs")
            .push(other["constructs"][1].clone());
        let response = wire_layout("same-base", &request).expect("two readings on one base");
        let readings = &response["lines"][0]["attachments"];
        assert_eq!(readings[0]["construct"], 1);
        assert_eq!(readings[1]["construct"], 2);
        assert_eq!(readings[0]["inline"], first, "{a} {b} {readings}");
        assert_eq!(readings[1]["inline"], second, "{a} {b} {readings}");
    }
}

fn parallel_group(mode: &str, alignment: &str, reading: u32) -> Value {
    let (range, cells) = if alignment == "start" {
        ([1, 3], 3)
    } else {
        ([0, 3], 6)
    };
    json!({
        "source": "\tab", "size": {"inline": 1000, "block": 1000}, "frame": "proportional",
        "clusters": [
            {"range": [0, 1], "advance": 1000}, {"range": [1, 2], "advance": 1000},
            {"range": [2, 3], "advance": 1000}
        ],
        "line_extent": 8000, "writing_mode": mode, "alignment": "start",
        "tab_stops": [{"position": 4000, "alignment": alignment}],
        "style": {"ruby.overhang_indent": "prohibited", "adjustment.hanging_punctuation": "none"},
        "constructs": [
            {"kind": "warichu", "range": [1, 3]},
            {"kind": "jidori", "range": range, "cells": cells},
            {"kind": "ruby", "range": [1, 3], "ruby_kind": "group",
             "annotation": {
                 "source": "r", "size": {"inline": 500, "block": 500}, "frame": "proportional",
                 "clusters": [{"range": [0, 1], "advance": reading}]
             },
             "runs": [{"base": [1, 3], "annotation": [0, 1]}]}
        ]
    })
}

#[test]
fn wire_tabbed_jidori_keeps_the_parallel_base_and_shares_ruby_clearance() {
    for (mode, sign) in [("horizontal-tb", 1), ("vertical-rl", -1)] {
        for (align, start, minimum) in [
            ("start", 4000, 7000),
            ("end", 3000, 6000),
            ("center", 3500, 6000),
        ] {
            for (width, side) in [(5000, 2000), (2500, 750), (1000, 0)] {
                let request = parallel_group(mode, align, width);
                let response = wire_layout("parallel-group", &request).expect("parallel base");
                let line = &response["lines"][0];
                let base = &line["clusters"];
                assert_eq!(response["diagnostics"], json!([]));
                assert_eq!(
                    line["inline_extent"],
                    minimum.max(start + 1000 + side),
                    "{line}"
                );
                assert_eq!(line["block_extent"], 1500, "{line}");
                assert_eq!(base[0]["advance"], start);
                assert_eq!(base[0]["block"], sign * 500);
                for index in [1, 2] {
                    assert_eq!(base[index]["inline"], start);
                    assert_eq!(base[index]["advance"], 1000);
                }
                assert_eq!(
                    [&base[1]["block"], &base[2]["block"]],
                    [&json!(0), &json!(sign * 1000)]
                );
                assert_eq!(line["attachments"][0]["inline"], start - side);
                assert_eq!(line["attachments"][0]["advance"], width);
            }
        }
    }
}

fn terminal_mono(mode: &str, stop: &Value, jidori: bool) -> Value {
    let mut constructs = vec![json!({
        "kind": "ruby", "ruby_kind": "mono", "range": [2, 3],
        "annotation": {
            "source": "r", "size": {"inline": 500, "block": 500}, "frame": "full-em",
            "clusters": [{"range": [0, 1], "advance": 3000}]
        },
        "runs": [{"base": [2, 3], "annotation": [0, 1]}]
    })];
    if jidori {
        constructs.push(json!({"kind": "jidori", "range": [0, 3], "cells": 6}));
    }
    json!({
        "source": "a\tb", "size": {"inline": 1000, "block": 1000}, "frame": "full-em",
        "clusters": [
            {"range": [0, 1], "advance": 1000}, {"range": [1, 2], "advance": 10},
            {"range": [2, 3], "advance": 1000}
        ],
        "line_extent": 20000, "writing_mode": mode, "alignment": "start",
        "tab_stops": [stop], "constructs": constructs
    })
}

#[test]
fn wire_tabbed_mono_uses_available_space_before_charging_the_line() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (align, position, start, gap, advance) in [
            ("start", 5000, 5000, 4000, 1000),
            ("end", 5000, 4000, 3000, 2000),
            ("center", 5000, 4500, 3500, 1500),
            ("end", 3000, 2000, 1000, 4000),
            ("start", 1500, 2000, 0, 4500),
            ("end", 1500, 2000, 0, 5000),
        ] {
            let stop = json!({"alignment": align, "position": position});
            for jidori in [false, true] {
                let request = terminal_mono(mode, &stop, jidori);
                let response = wire_layout("terminal-mono", &request).expect("terminal mono ruby");
                let line = &response["lines"][0];
                let base = &line["clusters"];
                let tail = if jidori { advance } else { 1000 };
                assert_eq!(line["inline_extent"], start + tail.max(2000), "{line}");
                assert_eq!(base[1]["advance"], gap, "{line}");
                assert_eq!(base[2]["inline"], start);
                assert_eq!(base[2]["advance"], tail);
                assert_eq!(line["attachments"][0]["inline"], start - 1000);
            }
        }
    }
}

#[test]
fn wire_tab_measures_the_reserved_width_of_a_following_jidori() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (align, start) in [("start", 7000), ("center", 5500), ("end", 4000)] {
            let stop = json!({"alignment": align, "position": 7000});
            let mut request = terminal_mono(mode, &stop, true);
            let only = json!({"kind": "jidori", "range": [2, 3], "cells": 3});
            request["constructs"][1] = only.clone();
            for ruby in [true, false] {
                if !ruby {
                    request["constructs"] = json!([only]);
                }
                let response = wire_layout("following-jidori", &request).expect("aligned field");
                let line = &response["lines"][0];
                assert_eq!(line["inline_extent"], start + 3000, "{line}");
                assert_eq!(line["clusters"][1]["advance"], start - 1000);
                assert_eq!(line["clusters"][2]["inline"], start);
                assert_eq!(line["clusters"][2]["advance"], 3000);
                if ruby {
                    assert_eq!(line["attachments"][0]["inline"], start - 1000);
                }
            }
        }
    }
}

#[test]
fn wire_initial_mono_moves_the_tab_without_changing_source_advances() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (align, gap) in [("start", 2000), ("center", 1500), ("end", 1000)] {
            let stop = json!({"alignment": align, "position": 5000});
            for cells in [0, 3, 6, 9] {
                let mut request = terminal_mono(mode, &stop, cells > 0);
                let reading = &mut request["constructs"][0];
                reading["range"] = json!([0, 1]);
                reading["runs"][0]["base"] = json!([0, 1]);
                if cells > 0 {
                    request["constructs"][1]["cells"] = json!(cells);
                }
                let response = wire_layout("initial-mono", &request).expect("initial mono ruby");
                let line = &response["lines"][0];
                let base = &line["clusters"];
                let floor = (cells * 1000).max(4000 + gap);
                let extent = if cells == 0 { floor } else { 1000 + floor };
                assert_eq!(base[0]["inline"], 1000);
                assert_eq!(base[0]["advance"], 1000, "{line}");
                assert_eq!(base[1]["inline"], 3000);
                assert_eq!(base[1]["advance"], gap);
                assert_eq!(base[2]["inline"], 3000 + gap);
                assert_eq!(base[2]["advance"], floor - 3000 - gap);
                assert_eq!(line["inline_extent"], extent);
                assert_eq!(line["attachments"][0]["inline"], 0);
            }
        }
    }
}

/// A line of three-byte characters, whose `漢` and the characters after it carry readings of so many half-em characters.
fn reduced_ruby(source: &str, readings: &[usize], measure: u32) -> Value {
    let ends = (3..=source.len()).step_by(3);
    let cells: Vec<_> = (0..source.len()).step_by(3).zip(ends).collect();
    let first = source.find('漢').unwrap_or_default();
    let bases = cells.iter().skip_while(|(start, _)| *start < first);
    let mut reading = String::new();
    let mut runs = Vec::new();
    let mut last = first;
    for ((start, end), count) in bases.zip(readings) {
        let before = reading.len();
        reading.extend(std::iter::repeat_n('r', *count));
        runs.push(json!({"base": [start, end], "annotation": [before, reading.len()]}));
        last = *end;
    }
    let cluster =
        |advance: u32| move |(start, end)| json!({"range": [start, end], "advance": advance});
    let marks: Vec<_> = (0..reading.len()).zip(1..).map(cluster(500)).collect();
    let clusters: Vec<_> = cells.into_iter().map(cluster(1000)).collect();
    json!({
        "source": source, "size": {"inline": 1000, "block": 1000}, "frame": "full-em",
        "clusters": clusters, "line_extent": measure, "alignment": "start",
        "style": {"adjustment.reduction_table": "table-3", "ruby.jukugo_layout": "phonetic"},
        "constructs": [{
            "kind": "ruby", "ruby_kind": if readings.len() > 1 { "jukugo" } else { "mono" },
            "range": [first, last], "runs": runs,
            "annotation": {
                "source": reading, "size": {"inline": 500, "block": 500},
                "frame": "full-em", "clusters": marks
            }
        }]
    })
}

#[test]
fn wire_one_base_preserves_ruby_space_at_each_reducible_mark() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (source, base, centered, phonetic) in [
            ("始、漢続尾", 2, (1750, 1500, 5000), (2000, 1500, 5000)),
            ("始。漢続尾", 2, (2000, 1750, 5250), (2000, 1500, 5000)),
            ("始」漢続尾", 2, (1750, 1500, 5000), (2000, 1500, 5000)),
            ("始漢「続尾", 1, (1250, 1000, 5000), (1000, 1000, 5000)),
            ("始・漢続尾", 2, (1500, 1250, 4750), (1750, 1250, 4750)),
            ("始漢・続尾", 1, (1250, 1000, 4750), (1000, 1000, 4750)),
        ] {
            let mut request = reduced_ruby(source, &[3], 4750);
            request["writing_mode"] = json!(mode);
            for (kind, (offset, reading, extent)) in [
                ("mono", centered),
                ("group", centered),
                ("jukugo", phonetic),
            ] {
                request["constructs"][0]["ruby_kind"] = json!(kind);
                let result =
                    wire_layout("reduced-ruby", &request).expect("one base with a reading");
                let line = &result["lines"][0];
                assert_eq!(line["range"], json!([0, source.len()]));
                assert_eq!(
                    line["clusters"][base]["inline"], offset,
                    "{kind} {mode} {source}"
                );
                assert_eq!(
                    line["attachments"][0]["inline"], reading,
                    "{kind} {mode} {source}"
                );
                assert_eq!(line["inline_extent"], extent, "{kind} {mode} {source}");
            }
        }
    }
}

#[test]
fn wire_reduction_keeps_a_reading_off_the_marks_beside_it() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (source, readings, measure, (index, inline), extent) in [
            ("始、漢続尾", &[3][..], 5000, (2, 1750), 5000),
            ("始、漢続尾", &[3], 4750, (2, 1750), 5000),
            ("始、漢続、尾", &[4], 6000, (2, 2000), 6000),
            ("始漢「続尾", &[3], 4750, (2, 2500), 5000),
            ("始・漢続尾", &[4], 5000, (2, 1750), 5250),
            ("始漢・", &[3], 3150, (2, 2250), 2750),
            ("始漢・", &[4], 3400, (2, 2750), 3500),
            ("始、漢字続、尾", &[3, 2], 6750, (2, 2000), 6750),
            ("始漢字「続、尾", &[1, 3], 6750, (3, 3500), 6750),
        ] {
            let mut request = reduced_ruby(source, readings, measure);
            request["writing_mode"] = json!(mode);
            let kinds = if readings.len() > 1 {
                &["jukugo"][..]
            } else {
                &["mono", "group"]
            };
            for kind in kinds {
                request["constructs"][0]["ruby_kind"] = json!(kind);
                let response = wire_layout("reduced-ruby", &request).expect("a reduced line");
                let line = &response["lines"][0];
                assert_eq!(
                    line["clusters"][index]["inline"], inline,
                    "{kind} {source}: {line}"
                );
                assert_eq!(line["inline_extent"], extent, "{kind} {source}: {line}");
            }
        }
        for (measure, end) in [(5000, 15), (4950, 12)] {
            let mut request = reduced_ruby("始、漢続尾次", &[3], measure);
            request["breaks"] =
                Value::from([12, 15].map(|at| json!({"offset": at, "kind": "allowed"})));
            request["writing_mode"] = json!(mode);
            let response = wire_layout("reduced-ruby-break", &request).expect("two lines");
            assert_eq!(response["lines"][0]["range"], json!([0, end]), "{response}");
        }
    }
}

/// A line whose characters between the first and the last stand in two sublines, which part at the `/`.
///
/// `！` ends a sentence, and `？` stands inside one.
fn two_sublines(kind: &str, sublines: &str) -> Value {
    let split = sublines.find('/').unwrap_or_default();
    let source = sublines.replace('/', "");
    let starts = source.char_indices().map(|(start, _)| start);
    let ends = starts.clone().skip(1).chain([source.len()]);
    let ranges = starts.clone().zip(ends.clone());
    let clusters: Vec<_> = ranges
        .zip(source.chars())
        .map(|(range, character)| match character {
            '！' => json!({"range": range, "advance": 1000, "role": "sentence-terminator"}),
            '？' => json!({"range": range, "advance": 1000, "role": "sentence-medial"}),
            _ => json!({"range": range, "advance": 1000}),
        })
        .collect();
    let inside = [ends.min(), starts.max()];
    let construct = if kind == "furiwake" {
        json!({"kind": kind, "range": inside, "columns": 2, "line_gap": 0})
    } else {
        json!({"kind": kind, "range": inside})
    };
    json!({
        "source": source, "size": {"inline": 1000, "block": 1000}, "frame": "full-em",
        "clusters": clusters, "line_extent": 9000, "alignment": "start",
        "breaks": [{"offset": split, "kind": "allowed"}], "constructs": [construct]
    })
}

#[test]
fn wire_a_subline_spaces_its_characters_like_a_line() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (kind, sublines, (index, inline), extent) in [
            ("warichu", "文ア！イ/ウエオ文", (3, 4000), 6000),
            ("furiwake", "文ア！イ/ウエオ文", (3, 4000), 6000),
            ("warichu", "文ア？イ/ウエオ文", (3, 3500), 5500),
            ("furiwake", "文ア？イ/ウエオ文", (3, 3500), 5500),
            ("warichu", "文アイ/ウ？文", (5, 3500), 4500),
            ("furiwake", "文アイ/ウ？文", (5, 3500), 4500),
            ("furiwake", "文アイ/ウエ𝑥文", (6, 4000), 5000),
        ] {
            let mut request = two_sublines(kind, sublines);
            request["writing_mode"] = json!(mode);
            request["style"] = json!({
                "classification.unlisted_code_point": "ideographic",
                "spacing.sentence_medial_dividing_mark": "quarter-em"
            });
            let response = wire_layout("sublines", &request).expect("two sublines");
            let line = &response["lines"][0];
            assert_eq!(
                line["clusters"][index]["inline"], inline,
                "{kind} {sublines}: {line}"
            );
            assert_eq!(line["inline_extent"], extent, "{kind} {sublines}: {line}");
        }
    }
}

#[test]
fn wire_ruby_clearance_follows_the_longest_subline() {
    let half = json!({"inline":500, "block":500});
    let reading = json!({
        "kind":"ruby", "range":[6,9], "ruby_kind":"mono",
        "annotation":{
            "source":"かんじ", "size":half, "frame":"full-em",
            "clusters":[
                {"range":[0,3], "advance":500}, {"range":[3,6], "advance":500},
                {"range":[6,9], "advance":500}
            ]
        },
        "runs":[{"base":[6,9], "annotation":[0,9]}]
    });
    for mode in ["horizontal-tb", "vertical-rl"] {
        for stack in [
            json!({"kind":"warichu", "range":[0,6]}),
            json!({"kind":"furiwake", "range":[0,6], "columns":2, "line_gap":0}),
        ] {
            let mut request = two_sublines("warichu", "甲/乙漢終");
            request["writing_mode"] = json!(mode);
            request["constructs"] = json!([stack, reading]);
            for (first, last) in [(1000, 500), (500, 1000), (1000, 1000)] {
                request["clusters"][0]["size"] = json!(half);
                request["clusters"][0]["advance"] = json!(first);
                request["clusters"][1]["size"] = json!(half);
                request["clusters"][1]["advance"] = json!(last);
                let layout =
                    wire_layout("stack-before-ruby", &request).expect("sublines and mono ruby");
                let line = &layout["lines"][0];
                assert_eq!(line["inline_extent"], 3500);
                assert_eq!(line["clusters"][2]["inline"], 1250);
                assert_eq!(line["attachments"][0]["inline"], 1000);
                assert_eq!(line["clusters"][3]["inline"], 2500);
            }
        }
    }
}

#[test]
fn wire_warichu_centers_on_the_depth_set_by_a_furiwake() {
    for (mode, first, second) in [("horizontal-tb", 562, 1062), ("vertical-rl", -563, -1063)] {
        let mut request = two_sublines("warichu", "甲/乙丙丁");
        request["writing_mode"] = json!(mode);
        request["constructs"] = json!([
            {"kind":"warichu", "range":[0,6]},
            {"kind":"furiwake", "range":[6,12], "columns":2, "line_gap":125}
        ]);
        request["breaks"] = json!([
            {"offset":3, "kind":"allowed"}, {"offset":9, "kind":"mandatory"}
        ]);
        for member in [0, 1] {
            request["clusters"][member]["size"] = json!({"inline":500, "block":500});
            request["clusters"][member]["advance"] = json!(500);
        }
        let layout = wire_layout("centered-warichu", &request).expect("two pairs of sublines");
        let line = &layout["lines"][0];
        assert_eq!(line["block_extent"], 2125);
        assert_eq!(line["clusters"][0]["block"], first);
        assert_eq!(line["clusters"][1]["block"], second);
    }
}

/// A single row inside a warichu keeps the positions and the width that the row has on its own.
#[test]
fn wire_a_warichu_counts_the_space_in_a_furiwake_once() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (text, role, extent) in [
            ("日ア？イ/ウエオ", Some("sentence-terminator"), 5000),
            ("日ア？イ/ウエオ", Some("sentence-medial"), 4500),
            ("日アキイ/ウエオ", None, 4000),
        ] {
            let mut request = two_sublines("warichu", text);
            let note = json!({"kind": "warichu", "range": [0, 21]});
            request["writing_mode"] = json!(mode);
            if let Some(role) = role {
                request["clusters"][2]["role"] = json!(role);
            }
            request["style"] = json!({"spacing.sentence_medial_dividing_mark": "quarter-em"});
            request["constructs"] = json!([note]);
            let plain = wire_layout("note", &request).expect("one warichu");
            let line = &plain["lines"][0];
            assert_eq!(line["inline_extent"], extent);
            assert_eq!(line["clusters"][3]["inline"], extent - 1000);
            for start in [3, 0] {
                let row = json!({
                    "kind": "furiwake", "range": [start, 12], "columns": 1, "line_gap": 0
                });
                for pair in [[&note, &row], [&row, &note]] {
                    request["constructs"] = json!(pair);
                    let nested = wire_layout("nested", &request).expect("one row inside a warichu");
                    let actual = &nested["lines"][0];
                    assert_eq!(actual["inline_extent"], extent, "{mode} {role:?} {start}");
                    assert_eq!(actual["clusters"][4]["inline"], 0, "{mode} {role:?}");
                    assert_eq!(actual["clusters"], line["clusters"], "{mode} {role:?}");
                }
            }
        }
    }
}

#[test]
fn wire_a_sentence_mark_affects_only_its_own_line() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for kind in ["warichu", "furiwake"] {
            for source in ["文アイ/ウ！文", "！アイ/ウエ文"] {
                let mut request = two_sublines(kind, source);
                request["writing_mode"] = json!(mode);
                let response = wire_layout("sentence", &request).expect("two sublines");
                let line = &response["lines"][0];
                assert_eq!(line["clusters"][1]["inline"], 1000);
                assert_eq!(line["clusters"][5]["inline"], 3000);
                assert_eq!(line["inline_extent"], 4000);
            }
        }
    }
}

#[test]
fn wire_an_ideographic_space_after_a_subline_keeps_its_width() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for kind in ["warichu", "furiwake"] {
            let mut request = two_sublines(kind, "文アイ/ウ！　続");
            request["writing_mode"] = json!(mode);
            request["constructs"][0]["range"] = json!([3, 15]);
            request["breaks"] = json!([
                {"offset": 9, "kind": "allowed"},
                {"offset": 15, "kind": "mandatory"}
            ]);
            let response = wire_layout("space", &request).expect("a space at the line head");
            let next = &response["lines"][1];
            assert_eq!(next["clusters"][1]["inline"], 1000);
            assert_eq!(next["inline_extent"], 2000);
        }
    }
}

/// The quarter em beside an equals sign separates it from a letter, not from an ideograph.
#[test]
fn wire_a_formula_spaces_an_unlisted_operand_by_the_style() {
    let clusters = [[0, 4], [4, 5], [5, 9]].map(|range| json!({"range": range, "advance": 500}));
    let request = |mode: &str, class: &str| {
        json!({
            "source": "𝑥=𝑦", "size": {"inline": 1000, "block": 1000},
            "frame": "proportional", "clusters": clusters.clone(),
            "line_extent": 9000, "alignment": "start", "writing_mode": mode,
            "style": {"classification.unlisted_code_point": class},
            "constructs": [{"kind": "formula", "range": [0, 9]}]
        })
    };
    for mode in ["horizontal-tb", "vertical-rl"] {
        let requests = ["by-frame", "ideographic"].map(|class| request(mode, class));
        let formulas = wire_layouts("unlisted-operand", &requests).expect("two formulas");
        for (formula, (sign, extent)) in formulas.iter().zip([(750, 2500), (500, 2000)]) {
            let line = &formula["lines"][0];
            assert_eq!(line["clusters"][1]["inline"], sign, "{line}");
            assert_eq!(line["inline_extent"], extent, "{line}");
        }
    }
}

/// A formula tells its sign from a letter, so no answer for an ambiguous character moves the sign.
#[test]
fn wire_a_sign_in_a_formula_keeps_its_class_under_every_style() {
    let filled = json!([{"offset": 10, "kind": "mandatory"}]);
    let parted = json!([{"offset": 1, "kind": "allowed"}]);
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (source, formula, extent, breaks) in [
            ("文=文字文", [3, 4], 4200, &filled),
            ("文+文字文", [3, 4], 4200, &filled),
            ("x=y", [0, 3], 2000, &parted),
            ("x+y", [0, 3], 2000, &parted),
        ] {
            let clusters: Vec<_> = source
                .char_indices()
                .map(|(start, character)| {
                    let range = [start, start + character.len_utf8()];
                    if character.is_ascii() {
                        json!({"range": range, "advance": 500, "frame": "proportional"})
                    } else {
                        json!({"range": range, "advance": 1000})
                    }
                })
                .collect();
            let requests = ["lowest-class", "highest-class"].map(|class| {
                json!({
                    "source": source, "size": {"inline": 1000, "block": 1000}, "frame": "full-em",
                    "clusters": clusters, "line_extent": extent, "breaks": breaks,
                    "alignment": "justify", "writing_mode": mode,
                    "style": {"classification.ambiguous_context": class},
                    "constructs": [{"kind": "formula", "range": formula}]
                })
            });
            let layouts = wire_layouts("sign-class", &requests).expect("two layouts");
            assert_eq!(layouts[1], layouts[0], "{source}");
        }
    }
}

/// The template with the range in each field that waits for one.
fn placed(template: &Value, range: &Value) -> Value {
    let mut value = template.clone();
    for field in ["/range", "/runs/0/base"] {
        if let Some(place) = value.pointer_mut(field) {
            *place = range.clone();
        }
    }
    value
}

/// A line of `文`, a neighbor in its construct, an operand, the neighbor again, and `文`.
///
/// The first request declares no formula, the second one over the operand, and the third one over each character inside.
fn formula_edges(
    mode: &str,
    (character, cluster, construct): (&str, &Value, &Value),
    operand: (&str, &Value),
) -> [Value; 3] {
    let end = ("文", &json!({"range": null, "advance": 1000}));
    let beside = (character, cluster);
    let pieces = [end, beside, operand, beside, end];
    let mut source = String::new();
    let ranges = pieces.map(|(piece, _)| {
        let start = source.len();
        source.push_str(piece);
        json!([start, source.len()])
    });
    let clusters = pieces.iter().zip(&ranges);
    let clusters: Vec<_> = clusters
        .map(|((_, template), range)| placed(template, range))
        .collect();
    let [_, before, middle, after, _] = &ranges;
    let around = [before, after].map(|range| placed(construct, range));
    let formula = json!({"kind": "formula", "range": null});
    [&[][..], &[middle], &[before, middle, after]].map(|formulas| {
        let formulas = formulas.iter().map(|range| placed(&formula, range));
        let around = around.iter().filter(|template| template.is_object());
        json!({
            "source": source, "size": {"inline": 1000, "block": 1000}, "frame": "full-em",
            "clusters": clusters, "constructs": around.cloned().chain(formulas).collect::<Vec<_>>(),
            "line_extent": 20000, "alignment": "start", "writing_mode": mode
        })
    })
}

/// Text rules decide the space between one end of a formula and the character beside it.
#[test]
fn wire_a_formula_keeps_the_space_of_the_text_around_it() {
    let full = json!({"range": null, "advance": 1000});
    let letter = json!({"range": null, "advance": 500, "frame": "proportional"});
    let numeral =
        json!({"range": null, "advance": 500, "frame": "half-em", "role": "grouped-numeral"});
    let unit =
        json!({"range": null, "advance": 500, "frame": "proportional", "role": "unit-symbol"});
    let sentence = json!({"range": null, "advance": 1000, "role": "sentence-terminator"});
    let note = json!({"range": null, "advance": 1000, "role": "warichu-bracket"});
    let plain = Value::Null;
    let mark = json!({
        "source": "か", "size": {"inline": 500, "block": 500}, "frame": "full-em",
        "clusters": [{"range": [0, 3], "advance": 500}]
    });
    let run = json!({"base": null, "annotation": [0, 3]});
    let [mono, jukugo] = ["mono", "jukugo"].map(|kind| {
        json!({"kind": "ruby", "ruby_kind": kind, "range": null, "annotation": mark, "runs": [run]})
    });
    let reference = json!({"kind": "reference-mark", "range": null, "annotation": mark});
    let dots = json!({"kind": "emphasis-dots", "range": null, "mark": "・"});
    let mut requests = Vec::new();
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (characters, cluster, construct) in [
            ("字あアぁー々「」〜？・。、…№℃%≠×\u{3000}", &full, &plain),
            ("！", &sentence, &plain),
            ("（）", &note, &plain),
            ("a ", &letter, &plain),
            ("m", &unit, &plain),
            ("5", &numeral, &plain),
            ("字", &full, &reference),
            ("字", &full, &dots),
            ("a", &letter, &dots),
            ("字", &full, &mono),
            ("字", &full, &jukugo),
            (
                "5",
                &numeral,
                &json!({"kind": "tate-chu-yoko", "range": null}),
            ),
        ] {
            for character in characters.chars().map(String::from) {
                let beside = (character.as_str(), cluster, construct);
                for operand in [("x", &letter), ("5", &numeral), ("式", &full)] {
                    requests.extend(formula_edges(mode, beside, operand));
                }
            }
        }
    }
    let responses = wire_layouts("formula-edges", &requests).expect("one line for each request");
    let lines = requests.chunks(3).zip(responses.chunks(3));
    let moved = lines.filter(|(_, edges)| edges[1] != edges[0] || edges[2] != edges[0]);
    let moved: Vec<_> = moved.map(|(edges, _)| edges[2].to_string()).collect();
    assert_eq!(moved, Vec::<String>::new());
}

#[test]
fn wire_odd_mono_distinguishes_centering_from_distributed_clearance() {
    let stop = json!({"alignment": "start", "position": 5000});
    for mode in ["horizontal-tb", "vertical-rl"] {
        for rem in ["leading", "trailing"] {
            for tabbed in [false, true] {
                let mut request = terminal_mono(mode, &stop, false);
                request["style"] = json!({"adjustment.remainder": rem});
                if !tabbed {
                    request["source"] = json!("a");
                    request["clusters"] = json!([{"range": [0, 1], "advance": 1000}]);
                    request["tab_stops"] = json!([]);
                }
                let reading = &mut request["constructs"][0];
                reading["range"] = json!([0, 1]);
                reading["runs"][0]["base"] = json!([0, 1]);
                reading["annotation"]["clusters"][0]["advance"] = json!(1665);
                let response = wire_layout("odd-mono", &request).expect("odd mono ruby");
                let line = &response["lines"][0];
                let shift = i32::from(!tabbed && rem == "leading");
                let advance = if tabbed { 1000 } else { 1333 - shift };
                assert_eq!(line["clusters"][0]["inline"], 332 + shift, "{line}");
                assert_eq!(line["clusters"][0]["advance"], advance);
                assert_eq!(line["attachments"][0]["inline"], shift);
                assert_eq!(line["inline_extent"], if tabbed { 6000 } else { 1665 });
            }
        }
    }
}

#[test]
fn wire_third_em_preserves_the_last_unit_before_the_next_expansion_stage() {
    let large = json!({"inline": i32::MAX, "block": 1000});
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (source, ranges, middle) in [
            ("あ漢aX", [[0, 3], [3, 6], [6, 7]], 1000),
            ("a漢あX", [[0, 1], [1, 4], [4, 7]], 715_828_883),
        ] {
            let mut clusters = Vec::new();
            for (character, range) in source.chars().zip(ranges) {
                let mut cluster = json!({"range": range, "advance": 1000});
                if character != 'あ' {
                    cluster["size"] = large.clone();
                }
                if character == 'a' {
                    cluster["frame"] = json!("proportional");
                }
                clusters.push(cluster);
            }
            clusters.push(json!({"range": [7, 8], "advance": 1000}));
            let request = json!({
                "source": source, "size": {"inline": 1000, "block": 1000}, "frame": "full-em",
                "clusters": clusters, "writing_mode": mode, "line_extent": 715_830_883,
                "alignment": "justify", "breaks": [{"offset": 7, "kind": "mandatory"}],
                "style": {"adjustment.japanese_latin_expansion_ceiling": "third-em"}
            });
            let response = wire_layout("third-em", &request).expect("third-em expansion");
            let line = &response["lines"][0];
            assert_eq!(line["inline_extent"], 715_830_883);
            assert_eq!(line["clusters"][1]["inline"], middle, "{line}");
            assert_eq!(line["clusters"][2]["inline"], 715_829_883);
        }
    }
}

#[test]
fn wire_spacing_reduction_cannot_rescue_an_unreachable_tab_stop() {
    let mut request = json!({
        "source":"漢A\t字", "size":{"inline":1000, "block":1000}, "frame":"full-em",
        "clusters":[
            {"range":[0,3], "advance":1000},
            {"range":[3,4], "advance":500, "frame":"proportional"},
            {"range":[4,5], "advance":1000},
            {"range":[5,8], "advance":1000}
        ],
        "line_extent":2750, "alignment":"start", "style":"jlreq-2020",
        "tab_stops":[{"position":1750, "alignment":"start"}]
    });
    for mode in ["horizontal-tb", "vertical-rl"] {
        request["writing_mode"] = json!(mode);
        for stop in [1749, 1750] {
            request["tab_stops"][0]["position"] = json!(stop);
            let layout = wire_layout("passed-stop", &request).expect("one tab");
            let lines = layout["lines"].as_array().expect("lines");
            assert_eq!(lines.len(), 2);
            assert_eq!(lines[0]["range"], json!([0, 4]));
            assert_eq!(lines[0]["inline_extent"], 1750);
            assert_eq!(lines[1]["range"], json!([4, 8]));
            assert_eq!(lines[1]["inline_extent"], stop + 1000);
            assert_eq!(layout["diagnostics"], json!([]));
        }
    }
}

#[test]
fn wire_search_resolves_the_next_stop_after_initial_ruby_moves_the_cursor() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (align, width, end, extent, gap) in [
            ("start", 9000, 3, 9500, 2000),
            ("start", 9500, 3, 9500, 2000),
            ("start", 10500, 6, 10500, 2000),
            ("center", 9000, 3, 9000, 1500),
            ("center", 10000, 9, 9500, 0),
            ("end", 9000, 3, 8500, 1000),
            ("end", 9500, 9, 9500, 0),
        ] {
            let first = json!({"alignment": "start", "position": 1500});
            let mut request = terminal_mono(mode, &first, true);
            request["source"] = json!("a\tb日月火水");
            request["line_extent"] = json!(width);
            request["tab_stops"] = json!([first, {"alignment": align, "position": 5000}]);
            request["constructs"][0]["range"] = json!([0, 1]);
            request["constructs"][0]["runs"][0]["base"] = json!([0, 1]);
            let clusters = request["clusters"].as_array_mut().expect("clusters");
            for (start, finish) in [(3, 6), (6, 9), (9, 12), (12, 15)] {
                clusters.push(json!({"range": [start, finish], "advance": 1000}));
            }
            request["breaks"] = Value::from(
                [3, 6, 9, 12].map(|offset| json!({"offset": offset, "kind": "allowed"})),
            );
            let layout = wire_layout("ruby-tab-search", &request).expect("search");
            let lines = layout["lines"].as_array().expect("chosen lines");
            assert_eq!(lines.len(), 2);
            assert_eq!(lines[0]["range"], json!([0, end]), "{layout}");
            assert_eq!(lines[0]["inline_extent"], extent);
            assert_eq!(lines[0]["clusters"][1]["advance"], gap);
            assert_eq!(lines[1]["range"], json!([end, 15]));
            assert_eq!(
                layout["diagnostics"][0]["code"] == "layout.overfull",
                extent > width
            );
        }
    }
}

#[test]
fn wire_orders_every_object_and_writes_one_compact_utf8_line() {
    let input = empty_request("日本".as_bytes());
    let output = output_with_stdin(wire_engine(), "ordered", &input).expect("empty document");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(output.stderr, Vec::<u8>::new());
    let expected = concat!(
        r#"{"id":"日本","protocol":"jlreq.conformance.paragraph/1","#,
        r#""response":{"diagnostics":[],"lines":[]},"spec":"jlreq-2020-08-11+unicode-17.0.0"}"#,
        "\n"
    );
    assert_eq!(utf8(&output.stdout), expected);
}

#[test]
fn wire_escapes_controls_and_preserves_the_scalars_of_an_id() {
    let controls = (0_u8..32).map(char::from).collect::<String>();
    let encoded = (0_u8..32)
        .map(|control| format!("\\u{control:04X}"))
        .collect::<Vec<_>>()
        .concat();
    let all = empty_request(encoded.as_bytes());
    let observed = document_exchange("controls", &all).expect("all controls");
    assert_eq!(
        observed.status.code(),
        Some(0),
        "{}",
        utf8(&observed.stderr)
    );
    let response = parse_json(&utf8(&observed.stdout)).expect("complete response");
    assert_eq!(response["id"], controls);
    let canonical = concat!(
        r#"{"id":"\u0000\u0001\u0002\u0003\u0004\u0005\u0006\u0007\b\t\n\u000b\f\r\u000e\u000f"#,
        r#"\u0010\u0011\u0012\u0013\u0014\u0015\u0016\u0017\u0018\u0019\u001a\u001b\u001c\u001d\u001e\u001f","#,
        r#""protocol":"jlreq.conformance.paragraph/1","response":{"diagnostics":[],"lines":[]},"#,
        r#""spec":"jlreq-2020-08-11+unicode-17.0.0"}"#,
        "\n"
    );
    assert_eq!(utf8(&observed.stdout), canonical);
    let input = empty_request(br#"x\u0000\u0008\u0009\u000A\u000C\u000D\u001B\/\"\\\uD834\uDD1E"#);
    let output = document_exchange("escaped-id", &input).expect("escaped id");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(output.stderr, Vec::<u8>::new());
    let expected = concat!(
        r#"{"id":"x\u0000\b\t\n\f\r\u001b/\"\\𝄞","protocol":"jlreq.conformance.paragraph/1","#,
        r#""response":{"diagnostics":[],"lines":[]},"spec":"jlreq-2020-08-11+unicode-17.0.0"}"#,
        "\n"
    );
    assert_eq!(utf8(&output.stdout), expected);
}

#[test]
#[ignore = "just conform-documents supplies three reference engines"]
fn wire_measurements_match_all_six_pairs() -> io::Result<()> {
    if option_env!("JLREQ_DOCUMENT_PEERS").is_none() {
        return Err(io::Error::other("run just conform-documents"));
    }
    measurements::exercise("", |probes| {
        let mut input = Vec::new();
        for probe in probes {
            let message = paragraph_message(&probe.id(), "request", &probe.request);
            writeln!(input, "{message}")?;
        }
        let output = document_exchange("measurements", &input)?;
        if !output.status.success() || !output.stderr.is_empty() {
            return Err(io::Error::other(format!(
                "measurements: {}: {}",
                output.status,
                utf8(&output.stderr)
            )));
        }
        let mut replies = Vec::new();
        for (index, line) in std::str::from_utf8(&output.stdout)
            .map_err(io::Error::other)?
            .lines()
            .enumerate()
        {
            let probe = probes
                .get(index)
                .ok_or_else(|| io::Error::other("extra reply"))?;
            let reply = parse_json(line)?;
            let response = reply
                .get("response")
                .ok_or_else(|| io::Error::other("missing response"))?;
            let expected = paragraph_message(&probe.id(), "response", response);
            let canonical = expected.to_string();
            if line != canonical {
                return Err(io::Error::other(format!(
                    "expected {expected}, got {line}, rerun just conform-documents"
                )));
            }
            replies.push(response.clone());
        }
        Ok(replies)
    })
}

fn document_message(id: &str, field: &str, body: &Value) -> Value {
    json!({
        "protocol": "jlreq.conformance.document/1",
        "spec": "jlreq-2020-08-11+unicode-17.0.0",
        "id": id,
        (field): body,
    })
}

fn register_engine(engines: &mut Vec<PathBuf>, peer: &Path) -> io::Result<()> {
    let path = fs::canonicalize(peer)?;
    let meta = fs::metadata(&path)?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid document engine {}", peer.display()),
        ));
    }
    for first in engines.iter() {
        if first == &path
            || (fs::metadata(first)?.len() == meta.len() && fs::read(first)? == fs::read(&path)?)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("duplicate document engine {}", peer.display()),
            ));
        }
    }
    engines.push(path);
    Ok(())
}

fn document_peers(paths: &std::ffi::OsStr) -> io::Result<[PathBuf; 3]> {
    let peers: [PathBuf; 3] = std::env::split_paths(paths)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|found: Vec<PathBuf>| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("expected three reference engines, got {}", found.len()),
            )
        })?;
    let mut engines = Vec::new();
    register_engine(&mut engines, Path::new(sample_engine().get_program()))?;
    for peer in &peers {
        register_engine(&mut engines, peer)?;
    }
    Ok(peers)
}

fn expect_duplicate_engine(candidates: [&Path; 3]) -> io::Result<()> {
    let paths = std::env::join_paths(candidates).map_err(io::Error::other)?;
    let Err(error) = document_peers(&paths) else {
        return Err(io::Error::other(format!("accepted {paths:?}")));
    };
    if error.kind() != io::ErrorKind::InvalidInput
        || !error.to_string().starts_with("duplicate document engine ")
    {
        return Err(error);
    }
    Ok(())
}

#[test]
fn a_copied_engine_cannot_supply_another_document_pair() -> io::Result<()> {
    let runner = Path::new(env!("CARGO_BIN_EXE_jlreq-conformance"));
    let test = std::env::current_exe()?;
    with_suite("copied-engine", &fs::read(runner)?, |copy| {
        expect_duplicate_engine([runner, &test, copy])
    })
}

fn engine_alias(engine: &Path) -> io::Result<PathBuf> {
    let directory = engine
        .parent()
        .ok_or_else(|| io::Error::other("missing engine directory"))?;
    let parent = directory
        .parent()
        .ok_or_else(|| io::Error::other("missing parent of engine directory"))?;
    let relative = engine.strip_prefix(parent).map_err(io::Error::other)?;
    Ok(directory.join("..").join(relative))
}

#[test]
fn a_document_engine_alias_resolves_outside_cargo() -> io::Result<()> {
    with_suite("engine-alias", b"engine", |engine| {
        let alias = engine_alias(engine)?;
        if alias == engine {
            return Err(io::Error::other(format!("alias repeats {engine:?}")));
        }
        let expected = fs::canonicalize(engine)?;
        let actual = fs::canonicalize(&alias)?;
        if actual != expected {
            return Err(io::Error::other(format!(
                "{alias:?} resolved to {actual:?}, expected {expected:?}"
            )));
        }
        Ok(())
    })
}

#[test]
fn a_repeated_engine_cannot_supply_six_pairs() -> io::Result<()> {
    let sample = Path::new(env!("CARGO_BIN_EXE_jlreq-sample-engine"));
    let runner = Path::new(env!("CARGO_BIN_EXE_jlreq-conformance"));
    let test = std::env::current_exe()?;
    let alias = engine_alias(runner)?;
    for candidates in [
        [sample, sample, sample],
        [runner, sample, &test],
        [runner, &test, &alias],
        [&test, runner, &test],
    ] {
        expect_duplicate_engine(candidates)?;
    }
    Ok(())
}

fn document_records(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split_inclusive(|&byte| byte == b'\n')
}

fn document_difference(
    label: &str,
    input: &[u8],
    (left, previous): (&str, &Output),
    (right, peer): (&str, &Output),
) -> io::Error {
    let detail = if previous.stdout == peer.stdout {
        format!(
            "{left} exited with {} and stderr {:?}, {right} exited with {} and stderr {:?}",
            previous.status,
            utf8(&previous.stderr),
            peer.status,
            utf8(&peer.stderr)
        )
    } else {
        let prefix = document_records(&previous.stdout)
            .zip(document_records(&peer.stdout))
            .take_while(|(before, after)| before == after)
            .count();
        let line = |bytes: &[u8]| {
            document_records(bytes)
                .nth(prefix)
                .map_or_else(|| "missing".to_owned(), |row| format!("{:?}", utf8(row)))
        };
        format!(
            "input {}, expected matching replies, {left} returned {}, {right} returned {}",
            line(input),
            line(&previous.stdout),
            line(&peer.stdout)
        )
    };
    io::Error::other(format!("{label} {detail}, rerun just conform-documents"))
}

#[test]
fn a_document_difference_names_only_the_first_disagreeing_input() {
    let reply = |value: &[u8]| Output {
        status: std::process::ExitStatus::default(),
        stdout: value.to_vec(),
        stderr: Vec::new(),
    };
    let input = b"unrelated\n3.1.2/vertical-rl/999\nother-rule\n";
    let first = reply(b"same\n1000\nlast\n");
    for (bytes, actual) in [
        (b"same\n998\nchanged\n".as_slice(), "998"),
        (b"same\n".as_slice(), "missing"),
    ] {
        let message = document_difference(
            "measurements",
            input,
            ("Rust", &first),
            ("OCaml", &reply(bytes)),
        )
        .to_string();
        for required in [
            "3.1.2/vertical-rl/999",
            "Rust",
            "OCaml",
            "1000",
            actual,
            "just conform-documents",
        ] {
            assert!(
                message.contains(required),
                "missing {required} in {message}"
            );
        }
        assert!(!message.contains("unrelated") && !message.contains("other-rule"));
    }
    let mut noisy = first.clone();
    noisy.stderr = b"unexpected warning".to_vec();
    let warning =
        document_difference("measurements", input, ("Rust", &first), ("OCaml", &noisy)).to_string();
    assert!(warning.contains("unexpected warning") && !warning.contains("other-rule"));
}

fn document_exchange(label: &str, input: &[u8]) -> io::Result<Output> {
    let Some(paths) = option_env!("JLREQ_DOCUMENT_PEERS") else {
        return output_with_stdin(wire_engine(), label, input);
    };
    let paths = document_peers(paths.as_ref())?;
    let output = output_with_stdin(sample_engine(), label, input)?;
    let mut earlier = vec![("Rust", &output)];
    let peers = paths
        .into_iter()
        .map(|path| output_with_stdin(fixture_process::executable(&path), label, input))
        .collect::<io::Result<Vec<_>>>()?;
    for (engine, peer) in ["Haskell", "OCaml", "Racket"].into_iter().zip(&peers) {
        for &(name, previous) in &earlier {
            if previous.status.code() != peer.status.code()
                || previous.stdout != peer.stdout
                || previous.stderr != peer.stderr
            {
                return Err(document_difference(
                    label,
                    input,
                    (name, previous),
                    (engine, peer),
                ));
            }
        }
        earlier.push((engine, peer));
    }
    Ok(output)
}

fn page_request(mode: &str, counts: [i32; 4], gaps: [i32; 2]) -> Value {
    let [em, characters, lines, columns] = counts;
    let [line_gap, column_gap] = gaps;
    json!({
        "writing_mode": mode,
        "page": {
            "em": em, "characters_per_line": characters, "lines_per_column": lines,
            "columns": columns, "line_gap": line_gap, "column_gap": column_gap
        },
        "blocks": [],
    })
}

#[test]
fn wire_document_reserves_the_parallel_area_before_placing_body_columns() {
    for (edge, mode, first, second) in [
        ("head", "vertical-rl", 31, 31),
        ("foot", "vertical-rl", 0, 0),
        ("right", "horizontal-tb", 0, 0),
        ("fore-edge", "horizontal-tb", 0, 31),
    ] {
        let mut request = page_request(mode, [8, 2, 1, 2], [0, 6]);
        request["page"]["parallel_area"] = json!({
            "edge":edge, "em":5, "characters_per_line":3
        });
        request["blocks"] = json!([one_cell("p"), one_cell("q"), one_cell("r"), one_cell("s")]);
        let record = checked_document_record("parallel-area", &request).expect("parallel grid");
        let response = &record["expected"];
        let vertical = mode == "vertical-rl";
        let axes = |along| if vertical { (8, along) } else { (along, 8) };
        let (width, height) = axes(69);
        assert_eq!(
            response["grid"],
            json!({"width":width,"height":height,"line_extent":16})
        );
        let rows = response["lines"].as_array().expect("body rows");
        assert_eq!(rows.len(), 4);
        for (i, inline) in [first, first + 22, second, second + 22]
            .into_iter()
            .enumerate()
        {
            let row = &rows[i];
            let (x, y) = if vertical { (0, inline) } else { (inline, 0) };
            assert_eq!((&row["x"], &row["y"]), (&json!(x), &json!(y)));
            assert_eq!(row["page"], i / 2 + 1);
            assert_eq!(row["column"], i % 2);
        }
        request["page"]["parallel_area"]["clearance"] = json!(0);
        request["page"]["parallel_area"]["line_gap"] = json!(1);
        request["page"]["parallel_area"]["note_gap"] = json!(0);
        request["page"]["parallel_area"]["adjustment"] =
            json!(if vertical { "spread" } else { "page" });
        let result = document_body("zero-clearance", &request).expect("adjacent notes");
        let (narrow, short) = axes(53);
        assert_eq!(
            result["grid"],
            json!({"width":narrow,"height":short,"line_extent":16})
        );
    }
}

#[test]
fn wire_document_checks_the_parallel_area_before_labels_and_blocks() -> io::Result<()> {
    for change in [
        json!(null),
        json!(false),
        json!([]),
        json!({}),
        json!({"edge":null}),
        json!({"edge":"head"}),
        json!({"edge":"foot"}),
        json!({"edge":"left"}),
        json!({"characters_per_line":0}),
        json!({"characters_per_line":4_294_967_296_i64}),
        json!({"characters_per_line":1_000_000_000}),
        json!({"em":8}),
        json!({"em":0}),
        json!({"em":-1}),
        json!({"em":"5"}),
        json!({"clearance":-1}),
        json!({"clearance":null}),
        json!({"clearance":2_147_483_622}),
        json!({"line_gap":-1}),
        json!({"line_gap":null}),
        json!({"note_gap":-1}),
        json!({"note_gap":2_147_483_648_i64}),
        json!({"adjustment":"spread"}),
        json!({"adjustment":"leaf"}),
        json!({"adjustment":false}),
        json!({"extra":0}),
    ] {
        let mut area = json!({"edge":"right","em":5,"characters_per_line":2});
        if let Some(changes) = change.as_object().filter(|map| !map.is_empty()) {
            area.as_object_mut().expect("area").extend(changes.clone());
        } else {
            area = change;
        }
        let mut request = page_request("horizontal-tb", [8, 2, 1, 1], [0, 0]);
        request["page"]["parallel_area"] = area;
        request["page"]["labels"] = json!({});
        request["blocks"] = json!(false);
        check_document_failure("bad-parallel-area", &request, "invalid parallel note area")?;
    }
    let mut request = page_request("vertical-rl", [8, 2, 1, 1], [0, 0]);
    request["page"]["parallel_area"] = json!({"edge":"fore-edge","em":5,"characters_per_line":2});
    check_document_failure("wrong-edge", &request, "invalid parallel note area")?;
    for missing in ["em", "edge", "characters_per_line"] {
        let mut absent = request.clone();
        let area = &mut absent["page"]["parallel_area"];
        area["edge"] = json!("head");
        area.as_object_mut().expect("note area").remove(missing);
        check_document_failure("missing-field", &absent, "invalid parallel note area")?;
    }
    request["page"]["orphan_minimum_lines"] = json!(0);
    check_document_failure(
        "limits-first",
        &request,
        "invalid page orphan_minimum_lines",
    )?;
    request["page"]["lines_per_column"] = json!(0);
    check_document_failure("grid-first", &request, "invalid page lines_per_column")
}

#[test]
fn wire_document_checks_the_combined_page_in_a_recorded_response() -> io::Result<()> {
    let mut request = page_request("horizontal-tb", [8, 2, 1, 1], [0, 0]);
    let body_only = document_body("body", &request)?;
    request["page"]["parallel_area"] = json!({
        "edge":"right","em":5,"characters_per_line":2,"clearance":2_147_483_621
    });
    let mut record = checked_document_record("exact-page", &request)?;
    if record["expected"]["grid"]["width"] != i32::MAX {
        return Err(io::Error::other("missing exact fit at the page limit"));
    }
    record["request"]["blocks"] = json!(false);
    check_record_failure("matching-grid", &record.to_string(), "invalid blocks")?;
    record["expected"] = body_only;
    check_record_failure(
        "partial-grid",
        &record.to_string(),
        "invalid expected response",
    )?;
    record["request"]["page"]["parallel_area"]["clearance"] = json!(2_147_483_622);
    check_record_failure(
        "too-large",
        &record.to_string(),
        "invalid parallel note area",
    )
}

#[test]
fn wire_document_matches_both_writing_modes_and_column_counts() {
    let mut input = String::new();
    let mut expected = String::new();
    for (id, mode, counts, gaps, width, height, measure) in [
        (
            "one-v",
            "vertical-rl",
            [9, 52, 18, 1],
            [8, 0],
            298,
            468,
            468,
        ),
        (
            "two-v",
            "vertical-rl",
            [9, 25, 21, 2],
            [6, 18],
            309,
            468,
            225,
        ),
        (
            "one-h",
            "horizontal-tb",
            [9, 35, 28, 1],
            [8, 0],
            315,
            468,
            315,
        ),
        (
            "two-h",
            "horizontal-tb",
            [8, 19, 40, 2],
            [4, 16],
            320,
            476,
            152,
        ),
    ] {
        let request = page_request(mode, counts, gaps);
        let response = json!({
            "grid": {"width": width, "height": height, "line_extent": measure},
            "diagnostics": [], "lines": [], "spreads": []
        });
        input.push_str(&document_message(id, "request", &request).to_string());
        input.push('\n');
        expected.push_str(&document_message(id, "response", &response).to_string());
        expected.push('\n');
    }
    let output = document_exchange("grid", input.as_bytes()).expect("four page grids");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(output.stderr, Vec::<u8>::new());
    assert_eq!(utf8(&output.stdout), expected);
}

#[test]
fn wire_document_runner_preserves_both_protocols_in_a_mixed_suite() {
    let mut paragraph = parse_json(&utf8(&empty_request(b"paragraph"))).expect("paragraph request");
    paragraph["rules"] = json!(["3.8.1"]);
    paragraph["expected"] = json!({"diagnostics": [], "lines": []});
    let mut page = document_message(
        "page",
        "request",
        &page_request("horizontal-tb", [8, 19, 40, 2], [4, 16]),
    );
    page["rules"] = json!(["2.4.2"]);
    page["expected"] = json!({
        "grid": {"width": 320, "height": 476, "line_extent": 152},
        "diagnostics": [], "lines": [], "spreads": []
    });
    for (first, last) in [(&paragraph, &page), (&page, &paragraph)] {
        let mut command = conformance();
        command.arg("run").arg(wire_engine().get_program()).arg("-");
        let output = output_with_stdin(
            command,
            "mixed-suite",
            format!("{first}\n{last}\n").as_bytes(),
        )
        .expect("the runner reads a mixed suite");
        assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    }
}

fn measured_block(id: &str, text: &Value) -> Value {
    json!({"id":id,"kind":"paragraph","text":text})
}

fn migrated_response(body: &Value) -> Value {
    if let Some(refusal) = body.get("refusal") {
        return json!({
            "refusal": {"block_id":"p","code":refusal["code"],"range":refusal["range"]},
        });
    }
    let tagged = |key: &str, field: &str| {
        body[key]
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| json!({"block_id":"p",(field):item}))
            .collect::<Vec<_>>()
    };
    json!({
        "grid":null, "spreads":[],
        "lines":tagged("lines", "line"),
        "diagnostics":tagged("diagnostics", "diagnostic"),
    })
}

#[test]
fn wire_document_wraps_each_paragraph_as_one_block_including_refusals() {
    let mut input = String::new();
    let mut expected = Vec::new();
    for (id, paragraph, answer) in published::paragraphs().expect("paragraph cases") {
        let id = format!("paragraph/{id}");
        let mut text = paragraph.as_object().expect("measured text").clone();
        let extent = text.remove("line_extent").expect("measure");
        let mode = text
            .remove("writing_mode")
            .unwrap_or_else(|| json!("horizontal-tb"));
        let block = measured_block("p", &Value::Object(text));
        let request = json!({"writing_mode":mode,"line_extent":extent,"blocks":[block]});
        input.push_str(&document_message(&id, "request", &request).to_string());
        input.push('\n');
        expected.push(document_message(
            &id,
            "response",
            &migrated_response(&answer),
        ));
    }
    assert_eq!(expected.len(), 233);
    let output =
        document_exchange("paragraph-migration", input.as_bytes()).expect("document cases");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(output.stderr, Vec::<u8>::new());
    let actual = utf8(&output.stdout);
    assert!(actual.ends_with('\n'));
    assert_eq!(actual.lines().count(), expected.len());
    for (line, message) in actual.lines().zip(expected) {
        assert_eq!(line, message.to_string(), "{}", message["id"]);
    }
}

#[test]
fn wire_document_keeps_local_byte_ranges_in_logical_block_order() {
    let text = json!({
        "source":"日", "size":{"inline":8,"block":8}, "frame":"full-em",
        "clusters":[{"range":[0,3],"advance":8}]
    });
    let request = json!({
        "writing_mode":"vertical-rl", "line_extent":16,
        "blocks":[measured_block("z",&text), measured_block("a",&text)]
    });
    let message = document_message("two-paragraphs", "request", &request);
    let output =
        document_exchange("two-paragraphs", format!("{message}\n").as_bytes()).expect("two blocks");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    let answer = parse_json(&utf8(&output.stdout)).expect("document");
    let lines = answer["response"]["lines"].as_array().expect("lines");
    assert_eq!(lines.len(), 2);
    for (item, id) in lines.iter().zip(["z", "a"]) {
        assert_eq!(item["block_id"], id);
        assert_eq!(item["line"]["range"], json!([0, 3]));
        assert_eq!(item["line"]["clusters"][0]["writing_mode"], "vertical-rl");
    }
}

fn document_body(label: &str, request: &Value) -> io::Result<Value> {
    let message = document_message(label, "request", request);
    let output = document_exchange(label, format!("{message}\n").as_bytes())?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(io::Error::other(utf8(&output.stderr).into_owned()));
    }
    let body = parse_json(std::str::from_utf8(&output.stdout).map_err(io::Error::other)?)?;
    body.get("response")
        .cloned()
        .ok_or_else(|| io::Error::other("missing document response"))
}

fn one_cell(id: &str) -> Value {
    measured_block(
        id,
        &json!({
            "source":"日", "size":{"inline":8,"block":8}, "frame":"full-em",
            "clusters":[{"range":[0,3],"advance":8}]
        }),
    )
}

#[test]
fn wire_document_orders_three_pages_in_two_spreads() {
    for (mode, recto, verso, cells) in [
        (
            "horizontal-tb",
            "right",
            "left",
            [(0, 0), (0, 12), (40, 0), (40, 12)],
        ),
        (
            "vertical-rl",
            "left",
            "right",
            [(12, 0), (0, 0), (12, 40), (0, 40)],
        ),
    ] {
        let mut request = page_request(mode, [8, 3, 2, 2], [4, 16]);
        let blocks = (1..=9).map(|i| one_cell(&format!("p{i}"))).collect();
        request["blocks"] = Value::Array(blocks);
        let body = document_body(mode, &request).expect("paginated blocks");
        let spreads = json!([
            {"index":0, "pages":[
                {"number":1, "side":recto, "columns":[{"index":0,"lines":[0,2]},{"index":1,"lines":[2,4]}]}
            ]},
            {"index":1, "pages":[
                {"number":2, "side":verso, "columns":[{"index":0,"lines":[4,6]},{"index":1,"lines":[6,8]}]},
                {"number":3, "side":recto, "columns":[{"index":0,"lines":[8,9]}]}
            ]}
        ]);
        assert_eq!(body["spreads"], spreads);
        let lines = body["lines"].as_array().expect("lines");
        assert_eq!(lines.len(), 9);
        for (index, (row, (x, y))) in lines.iter().zip(cells.into_iter().cycle()).enumerate() {
            assert_eq!(row["block_id"], format!("p{}", index + 1));
            assert_eq!(row["line"]["range"], json!([0, 3]));
            assert_eq!(row["page"], index / 4 + 1);
            assert_eq!(row["column"], (index / 2) % 2);
            assert_eq!((&row["x"], &row["y"]), (&json!(x), &json!(y)));
        }
    }
}

#[test]
fn validator_checks_a_single_contiguous_partition_of_the_document_lines() {
    let mut request = page_request("vertical-rl", [8, 3, 1, 2], [4, 16]);
    request["blocks"] = json!([one_cell("a"), one_cell("b")]);
    let body = document_body("partition", &request).expect("two columns");
    let valid = document_message("partition", "response", &body);
    for (path, replacement) in [
        ("", Value::Null),
        ("/response/spreads/0/pages/0/columns/1/lines", json!([0, 2])),
        ("/response/spreads/0/pages/0/columns/0/lines", json!([1, 2])),
        ("/response/spreads/0/pages/0/columns/1/lines", json!([1, 3])),
        ("/response/spreads/0/pages/0/number", json!(2)),
        ("/response/spreads/0/index", json!(1)),
        ("/response/lines/1/column", json!(0)),
        ("/response/lines/0/page", json!(2)),
        ("/response/lines/0/y", json!(-1)),
        ("/response/spreads", json!([])),
    ] {
        let mut message = valid.clone();
        let status = if path.is_empty() {
            0
        } else {
            *message.pointer_mut(path).expect("field") = replacement;
            2
        };
        let mut command = conformance();
        command.arg("validate");
        let output =
            output_with_stdin(command, "page-partition", format!("{message}\n").as_bytes())
                .expect("validation");
        assert_eq!(
            output.status.code(),
            Some(status),
            "{path}: {}",
            utf8(&output.stderr)
        );
    }
}

fn heading_block(span: i32, move_even: bool) -> Value {
    let mut block = one_cell("heading");
    if let Some(fields) = block.as_object_mut() {
        fields.insert("kind".to_owned(), json!("heading"));
        fields.insert("line_span".to_owned(), json!(span));
        if move_even {
            fields.insert("even_page_end".to_owned(), json!("move"));
        }
    }
    block
}

#[test]
fn wire_document_places_the_heading_as_in_figures_216_and_217() {
    for (mode, preceding, move_even, page, x, y, following) in [
        ("vertical-rl", 2, false, 2, 36, 0, 2),
        ("vertical-rl", 3, false, 2, 36, 0, 2),
        ("vertical-rl", 7, false, 2, 12, 0, 3),
        ("vertical-rl", 7, true, 3, 36, 0, 3),
        ("vertical-rl", 8, false, 3, 36, 0, 3),
        ("horizontal-tb", 2, false, 2, 0, 12, 2),
        ("horizontal-tb", 7, false, 3, 0, 12, 3),
    ] {
        let mut request = page_request(mode, [8, 4, 5, 1], [4, 0]);
        let mut blocks: Vec<_> = (0..preceding).map(|i| one_cell(&format!("p{i}"))).collect();
        blocks.push(heading_block(3, move_even));
        blocks.push(one_cell("following"));
        request["blocks"] = Value::Array(blocks);
        let body = document_body("heading-at-foot", &request).expect("heading layout");
        let rows = body["lines"].as_array().expect("logical lines");
        let heading = rows.get(preceding).expect("placed heading");
        assert_eq!(rows.len(), preceding + 2);
        assert_eq!(heading["block_id"], "heading");
        assert_eq!(heading["page"], page, "{mode} {preceding}");
        assert_eq!(heading["x"], x);
        assert_eq!(heading["y"], y);
        assert_eq!(rows.last().expect("main text")["page"], following);
    }
}

#[test]
fn wire_document_centers_measured_headings_and_refuses_a_lost_block() {
    let mut request = page_request("vertical-rl", [8, 4, 5, 1], [4, 0]);
    let mut heading = heading_block(2, false);
    heading["text"]["size"]["block"] = json!(11);
    request["blocks"] = json!([heading, one_cell("body")]);
    let body = document_body("even-reservation", &request).expect("center a measured heading");
    assert_eq!(body["lines"][0]["x"], 41);
    assert_eq!(body["lines"][1]["x"], 24);
    for span in [1, 6] {
        request["blocks"][0]["line_span"] = json!(span);
        let response = document_body("large-heading", &request).expect("refused heading");
        assert_eq!(
            response,
            json!({"refusal":{"block_id":"heading","code":"layout.heading-does-not-fit","range":[0,3]}})
        );
    }
}

#[test]
fn wire_document_honors_heading_starts_and_preserves_blank_leaves() {
    for (mode, before, columns, boundary, page, column) in [
        ("vertical-rl", 0, 1, "recto", 1, 0),
        ("vertical-rl", 1, 1, "recto", 3, 0),
        ("vertical-rl", 5, 1, "recto", 3, 0),
        ("vertical-rl", 8, 1, "recto", 3, 0),
        ("horizontal-tb", 0, 1, "verso", 2, 0),
        ("horizontal-tb", 1, 1, "page", 2, 0),
        ("horizontal-tb", 1, 1, "recto", 3, 0),
        ("vertical-rl", 1, 2, "column", 1, 1),
        ("vertical-rl", 4, 2, "column", 1, 1),
        ("vertical-rl", 5, 2, "page", 2, 0),
        ("vertical-rl", 1, 2, "recto", 3, 0),
        ("vertical-rl", 1, 2, "auto", 1, 0),
    ] {
        let mut request = page_request(mode, [8, 3, 4, columns], [2, 4]);
        let mut blocks = (0..before)
            .map(|i| one_cell(&format!("b{i}")))
            .collect::<Vec<_>>();
        let mut heading = heading_block(2, false);
        heading["break_before"] = json!(boundary);
        blocks.push(heading);
        blocks.push(one_cell("after"));
        request["blocks"] = Value::Array(blocks);
        let body = document_body("start-heading", &request).expect("document with section break");
        let rows = body["lines"].as_array().expect("all lines");
        let title = rows.get(before).expect("placed heading");
        assert_eq!(title["page"], page, "{mode} {before} {boundary}");
        assert_eq!(title["column"], column, "{mode} {before} {boundary}");
        let pages = body["spreads"]
            .as_array()
            .expect("spreads")
            .iter()
            .flat_map(|spread| spread["pages"].as_array().into_iter().flatten())
            .collect::<Vec<_>>();
        assert_eq!(pages.len(), page);
        for (i, p) in pages.iter().enumerate() {
            assert_eq!(p["number"], i + 1);
            let blank = rows.iter().all(|line| line["page"] != i + 1);
            assert_eq!(p["columns"] == json!([]), blank);
        }
    }
}

#[test]
fn wire_document_balances_only_horizontal_closing_columns() {
    for (mode, lines, boundary, heights) in [
        ("horizontal-tb", 7, "end", [3, 3, 1]),
        ("horizontal-tb", 8, "page", [3, 3, 2]),
        ("horizontal-tb", 6, "recto", [2, 2, 2]),
        ("horizontal-tb", 5, "verso", [2, 2, 1]),
        ("horizontal-tb", 3, "column", [3, 0, 0]),
        ("vertical-rl", 7, "end", [4, 3, 0]),
        ("vertical-rl", 8, "page", [4, 4, 0]),
        ("horizontal-tb", 19, "end", [3, 3, 1]),
    ] {
        let mut request = page_request(mode, [8, 3, 4, 3], [2, 4]);
        let mut blocks = (0..lines)
            .map(|i| one_cell(&format!("b{i}")))
            .collect::<Vec<_>>();
        if boundary != "end" {
            let mut heading = heading_block(2, false);
            heading["break_before"] = json!(boundary);
            blocks.push(heading);
            blocks.push(one_cell("after"));
        }
        request["blocks"] = Value::Array(blocks);
        let body = document_body("closing-columns", &request).expect("page lines");
        let rows = body["lines"].as_array().expect("all rows");
        let page = (lines - 1) / 12 + 1;
        let start = (page - 1) * 12;
        let mut expected = Vec::new();
        for (column, height) in heights.into_iter().enumerate() {
            for slot in 0..height {
                let (x, y) = if mode == "vertical-rl" {
                    (30 - slot * 10, column * 28)
                } else {
                    (column * 28, slot * 10)
                };
                expected.push(json!([page, column, x, y]));
            }
        }
        let actual = rows
            .iter()
            .take(lines)
            .skip(start)
            .map(|row| json!([row["page"], row["column"], row["x"], row["y"]]))
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{mode} {lines} {boundary}");
        if start > 0 {
            assert_eq!(rows.get(start - 1).expect("full page")["y"], 30);
        }
    }
}

#[test]
fn wire_document_counts_the_heading_reservation_when_closing_a_page() {
    let mut request = page_request("horizontal-tb", [8, 3, 5, 2], [2, 4]);
    let mut blocks = vec![heading_block(2, false)];
    blocks.extend((0..5).map(|i| one_cell(&format!("b{i}"))));
    request["blocks"] = Value::Array(blocks);
    let body = document_body("closing-heading", &request).expect("heading reservation");
    let rows = body["lines"].as_array().expect("rows");
    let coords = rows
        .iter()
        .map(|r| json!([r["x"], r["y"]]))
        .collect::<Vec<_>>();
    assert_eq!(
        Value::Array(coords),
        json!([[0, 5], [0, 20], [0, 30], [28, 0], [28, 10], [28, 20]])
    );
}

fn footnote(id: &str, block_id: &str, count: usize) -> Value {
    measured_note(id, block_id, count, ("footnote", 6))
}

fn measured_note(id: &str, block_id: &str, count: usize, (kind, cell): (&str, i32)) -> Value {
    let source = "注".repeat(count);
    let boundaries = source
        .char_indices()
        .map(|(offset, _)| offset)
        .chain(std::iter::once(source.len()))
        .collect::<Vec<_>>();
    let clusters = boundaries
        .windows(2)
        .map(|range| json!({"range":range,"advance":cell}))
        .collect::<Vec<_>>();
    let breaks = source
        .char_indices()
        .skip(1)
        .map(|(offset, _)| json!({"offset":offset,"kind":"mandatory"}))
        .collect::<Vec<_>>();
    json!({
        "id":id,"kind":kind,"anchor":{"block_id":block_id,"offset":0},
        "text":{
            "source":source, "size":{"inline":cell,"block":cell}, "frame":"full-em",
            "clusters":clusters,"breaks":breaks,
        }
    })
}

fn parallel_request(mode: &str, edge: &str, lines: i32) -> Value {
    json!({
        "writing_mode":mode,"blocks":[],
        "page":{
            "em":8,"characters_per_line":2,"lines_per_column":lines,"columns":1,
            "line_gap":0,"column_gap":0,
            "parallel_area":{"edge":edge,"em":4,"characters_per_line":2}
        }
    })
}

#[test]
fn wire_document_counts_the_rounded_note_gap_and_checks_parallel_lines_first() {
    for (mode, edge, kind, side_page) in [
        ("horizontal-tb", "fore-edge", "footnote", 2),
        ("vertical-rl", "head", "sidenote", 3),
    ] {
        let mut request = page_request(mode, [8, 3, 17, 1], [0, 0]);
        request["page"]["parallel_area"] = json!({"edge":edge,"em":4,"characters_per_line":2});
        let text = json!({
            "source":"日本","size":{"inline":8,"block":8},"frame":"full-em",
            "clusters":[{"range":[0,3],"advance":8},{"range":[3,6],"advance":8}]
        });
        request["blocks"] = json!([measured_block("z", &text), measured_block("a", &text)]);
        request["notes"] = json!([
            measured_note("margin", "a", 1, (kind, 6)),
            measured_note("band", "a", 1, ("parallel", 4))
        ]);
        let mut answer = |margin: i32, band: i32| {
            request["notes"][0]["text"]["size"]["block"] = json!(margin);
            request["notes"][1]["text"]["size"]["block"] = json!(band);
            checked_document_record("note-capacity", &request).expect("note capacity")["expected"]
                .clone()
        };
        let exact = answer(89, 136);
        let lines = exact["lines"].as_array().expect("placed rows");
        assert_eq!(
            lines.len(),
            4,
            "the note (89), gap (45) and separator (2) fill the column"
        );
        assert_eq!(lines[2]["block_id"], "band");
        assert_eq!(lines[2]["line"]["block_extent"], 136);
        assert_eq!(lines[3]["block_id"], "margin");
        assert_eq!(lines[3]["page"], side_page);
        assert_eq!(lines[3]["line"]["block_extent"], 89);
        let refusal = |id: &str, role: &str| json!({"refusal":{"block_id":id,"code":format!("layout.{role}-does-not-fit"),"range":[0,3]}});
        assert_eq!(answer(90, 136), refusal("margin", kind));
        assert_eq!(answer(89, 137), refusal("band", "line"));
        assert_eq!(answer(90, 137), refusal("band", "line"));
    }
}

#[test]
fn wire_document_orders_note_lines_by_anchor_and_warnings_by_input() {
    for (mode, edge, kind) in [
        ("horizontal-tb", "fore-edge", "footnote"),
        ("vertical-rl", "head", "sidenote"),
    ] {
        let mut request = page_request(mode, [8, 3, 14, 1], [2, 0]);
        request["page"]["parallel_area"] = json!({"edge":edge,"em":4,"characters_per_line":2});
        let text = json!({
            "source":"日本","size":{"inline":8,"block":8},"frame":"full-em",
            "clusters":[{"range":[0,3],"advance":8},{"range":[3,6],"advance":8}]
        });
        request["blocks"] = json!([measured_block("z", &text), measured_block("a", &text)]);
        let margin = (kind, 6);
        let band = ("parallel", 4);
        let mut notes = [
            measured_note("late", "a", 1, margin),
            measured_note("side", "z", 1, margin),
            measured_note("parallel", "a", 1, band),
            measured_note("earlier", "z", 2, margin),
            measured_note("near", "z", 1, band),
            measured_note("same", "z", 1, margin),
            measured_note("again", "z", 1, band),
        ];
        notes[1]["anchor"]["offset"] = json!(3);
        notes[2]["anchor"]["offset"] = json!(3);
        for note in &mut notes {
            note["text"]["size"]["block"] = json!(4);
            for cluster in note["text"]["clusters"].as_array_mut().expect("clusters") {
                cluster["advance"] = json!(36);
            }
        }
        request["notes"] = json!(notes);
        let record = checked_document_record("note-order", &request).expect("registered notes");
        let ids = |key: &str| {
            record["expected"][key]
                .as_array()
                .expect("items")
                .iter()
                .map(|line| line["block_id"].as_str().expect("block identifier"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids("lines"),
            [
                "z", "a", "earlier", "earlier", "same", "side", "late", "near", "again", "parallel"
            ]
        );
        assert_eq!(
            ids("diagnostics"),
            [
                "late", "side", "parallel", "earlier", "earlier", "near", "same", "again"
            ]
        );
        let lines = &record["expected"]["lines"];
        assert_eq!(lines[2]["line"]["range"], json!([0, 3]));
        assert_eq!(lines[3]["line"]["range"], json!([3, 6]));
    }
}

#[test]
fn wire_document_carries_parallel_notes_in_stable_reference_order() {
    for (edge, left) in [("fore-edge", 0), ("right", 32)] {
        let mut request = parallel_request("horizontal-tb", edge, 2);
        request["blocks"] = json!([one_cell("a"), one_cell("b")]);
        request["notes"] = json!([
            measured_note("local", "b", 1, ("parallel", 4)),
            measured_note("split", "a", 4, ("parallel", 4)),
            measured_note("also", "b", 1, ("parallel", 4))
        ]);
        let record = checked_document_record("parallel-carry", &request).expect("continued notes");
        let rows = record["expected"]["lines"].as_array().expect("placed rows");
        let positions = rows
            .iter()
            .map(|row| json!([row["block_id"], row["page"], row["x"], row["y"]]))
            .collect::<Vec<_>>();
        assert_eq!(
            Value::Array(positions),
            json!([
                ["a", 1, 0, 0],
                ["b", 1, 0, 8],
                ["split", 1, 32, 0],
                ["split", 1, 32, 6],
                ["split", 1, 32, 12],
                ["split", 2, left, 0],
                ["local", 2, left, 6],
                ["also", 2, left, 12]
            ])
        );
        assert_eq!(
            rows[4]["parallel_note"],
            json!({
                "anchor":{"block_id":"a","offset":0},"previous":null,"next":[2,0]
            })
        );
        assert_eq!(rows[5]["parallel_note"]["previous"], json!([1, 0]));
        assert!(rows[5]["parallel_note"]["next"].is_null());
        assert_eq!(rows[5]["line"]["range"], json!([9, 12]));
        assert_eq!(rows[6]["measure"], 8);
        assert_eq!(rows[7]["parallel_note"]["anchor"]["block_id"], "b");
    }
}

#[test]
fn wire_document_adjusts_parallel_notes_over_the_selected_vertical_spread() {
    for (adjustment, count, expected) in [
        ("page", 2, json!([[3, 4], [4, 4]])),
        ("spread", 1, json!([[3, 4]])),
        ("spread", 2, json!([[2, 0], [3, 4]])),
        ("spread", 3, json!([[2, 4], [3, 4], [4, 4]])),
    ] {
        for (edge, along) in [("head", 0), ("foot", 32)] {
            let mut request = parallel_request("vertical-rl", edge, 1);
            request["page"]["parallel_area"]["adjustment"] = json!(adjustment);
            request["blocks"] = json!([one_cell("a"), one_cell("b"), one_cell("c")]);
            request["notes"] = json!([measured_note("n", "c", count, ("parallel", 4))]);
            let record = checked_document_record("parallel-spread-adjustment", &request)
                .expect("vertical notes");
            let rows = record["expected"]["lines"].as_array().expect("lines");
            let positions = rows
                .iter()
                .filter(|r| r["block_id"] == "n")
                .map(|r| {
                    assert_eq!(r["y"], along);
                    assert_eq!(r["parallel_note"]["anchor"]["block_id"], "c");
                    json!([r["page"], r["x"]])
                })
                .collect::<Vec<_>>();
            assert_eq!(Value::Array(positions), expected, "{adjustment} {count}");
        }
    }
}

#[test]
fn wire_document_keeps_parallel_notes_out_of_the_body_break_search() {
    let mut request = page_request("horizontal-tb", [8, 4, 6, 2], [4, 8]);
    request["page"]["parallel_area"] = json!({
        "edge":"right","em":4,"characters_per_line":3,"line_gap":1,"note_gap":3
    });
    request["blocks"] = json!([heading_block(2, false), one_cell("a"), one_cell("b")]);
    request["notes"] = json!([footnote("note", "a", 4)]);
    request["illustrations"] = json!([{"id":"plate","anchor":{"block_id":"b","offset":0},"size":{"inline":16,"block":20}}]);
    let base = document_body("parallel-body-only", &request).expect("body with a footnote");
    request["notes"] = json!([
        measured_note("p", "a", 2, ("parallel", 4)),
        footnote("note", "a", 4),
        measured_note("q", "a", 1, ("parallel", 4))
    ]);
    let record = checked_document_record("parallel-mixed", &request).expect("separate notes");
    let (notes, ordinary): (Vec<_>, Vec<_>) = record["expected"]["lines"]
        .as_array()
        .expect("rows")
        .iter()
        .cloned()
        .partition(|r| r.get("parallel_note").is_some());
    assert_eq!(Value::Array(ordinary), base["lines"]);
    let positions = notes
        .iter()
        .map(|r| json!([r["page"], r["column"], r["x"], r["y"], r["measure"]]))
        .collect::<Vec<_>>();
    assert_eq!(
        Value::Array(positions),
        json!([[1, 1, 88, 24, 12], [1, 1, 88, 29, 12], [1, 1, 88, 36, 12]])
    );
}

#[test]
fn wire_document_requires_a_parallel_area_cell_and_body_mark() -> io::Result<()> {
    let missing = "a parallel note requires a reserved area on the page";
    for mut request in [
        page_request("vertical-rl", [8, 2, 1, 1], [0, 0]),
        page_request("horizontal-tb", [8, 2, 1, 1], [0, 0]),
        json!({"writing_mode":"horizontal-tb","line_extent":16,"blocks":[]}),
    ] {
        request["notes"] = json!([{"kind":"parallel"}]);
        check_document_failure("missing-parallel-area", &request, missing)?;
    }
    let mut request = parallel_request("horizontal-tb", "right", 1);
    request["blocks"] = json!([one_cell("a")]);
    for (count, size) in [(0, 4), (1, 5)] {
        request["notes"] = json!([measured_note("n", "missing", count, ("parallel", size))]);
        check_document_failure("bad-parallel-cell", &request, "invalid parallel note")?;
    }
    request["notes"] = json!([measured_note("n", "a", 1, ("parallel", 4))]);
    request["notes"][0]["anchor"]["offset"] = json!(1);
    let line = document_message("invalid", "request", &request);
    check_diagnostic(
        "bad-parallel-mark",
        &line.to_string(),
        "a parallel note must reference the start of a body cluster",
    )
}

#[test]
fn wire_document_refuses_a_deep_parallel_line_and_continues() {
    let mut request = parallel_request("horizontal-tb", "fore-edge", 1);
    request["blocks"] = json!([one_cell("a")]);
    request["notes"] = json!([measured_note("n", "a", 1, ("parallel", 4))]);
    request["notes"][0]["text"]["size"]["block"] = json!(9);
    let invalid = document_message("deep", "request", &request);
    let refused = document_message(
        "deep",
        "response",
        &json!({
            "refusal":{"code":"layout.line-does-not-fit","block_id":"n","range":[0,3]}
        }),
    );
    let empty = page_request("horizontal-tb", [8, 2, 1, 1], [0, 0]);
    let after = document_message("after", "request", &empty);
    let kept = document_message(
        "after",
        "response",
        &json!({
            "grid":{"width":16,"height":8,"line_extent":16},"spreads":[],"lines":[],"diagnostics":[]
        }),
    );
    let output = document_exchange("deep-parallel", format!("{invalid}\n{after}\n").as_bytes())
        .expect("responses");
    assert!(output.status.success(), "{}", utf8(&output.stderr));
    assert_eq!(utf8(&output.stdout), format!("{refused}\n{kept}\n"));
}

#[test]
fn wire_document_carries_a_split_footnote_before_the_next_mark() {
    for (columns, page, column, next_x) in [(1, 2, 0, 0), (2, 1, 1, 40)] {
        let mut request = page_request("horizontal-tb", [8, 4, 4, columns], [4, 8]);
        request["blocks"] = json!([one_cell("a"), one_cell("b")]);
        request["notes"] = json!([footnote("local", "b", 1), footnote("split", "a", 4)]);
        let body = document_body("carry-note", &request).expect("page with a continued footnote");
        let rows = body["lines"].as_array().expect("placed lines");
        let coords = rows
            .iter()
            .map(|r| json!([r["block_id"], r["page"], r["column"], r["x"], r["y"]]))
            .collect::<Vec<_>>();
        assert_eq!(
            Value::Array(coords),
            json!([
                ["a", 1, 0, 0, 0],
                ["split", 1, 0, 2, 20],
                ["split", 1, 0, 2, 29],
                ["split", 1, 0, 2, 38],
                ["b", page, column, next_x, 0],
                ["split", page, column, next_x + 2, 29],
                ["local", page, column, next_x + 2, 38]
            ])
        );
        let ranges = rows
            .iter()
            .filter(|row| row["block_id"] == "split")
            .map(|row| row["line"]["range"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            Value::Array(ranges),
            json!([[0, 3], [3, 6], [6, 9], [9, 12]])
        );
        assert_eq!(
            body["lines"][1]["footnote"]["rule"],
            json!({"x":0,"y":15,"length":10,"thickness":1})
        );
        assert_eq!(body["lines"][3]["footnote"]["next"], json!([page, column]));
        assert_eq!(body["lines"][5]["footnote"]["previous"], json!([1, 0]));
        assert_eq!(
            body["lines"][5]["footnote"]["anchor"],
            json!({"block_id":"a","offset":0})
        );
        assert_eq!(
            body["lines"][5]["footnote"]["rule"],
            json!({"x":next_x,"y":24,"length":10,"thickness":1})
        );
        assert_eq!(
            body["lines"][6]["footnote"]["anchor"],
            json!({"block_id":"b","offset":0})
        );
    }
}

#[test]
fn validator_keeps_footnote_links_reciprocal_and_anchors_in_the_body() {
    let mut request = page_request("horizontal-tb", [8, 4, 4, 2], [4, 8]);
    request["blocks"] = json!([one_cell("a"), one_cell("b")]);
    request["notes"] = json!([footnote("split", "a", 4), footnote("local", "b", 1)]);
    let body = document_body("validate-notes", &request).expect("response with notes");
    let valid = document_message("validate-notes", "response", &body);
    for (path, replacement) in [
        ("", Value::Null),
        (
            "/response/lines/1/footnote/anchor/block_id",
            json!("missing"),
        ),
        ("/response/lines/5/footnote/anchor/offset", json!(1)),
        ("/response/lines/5/footnote/anchor/block_id", json!("b")),
        ("/response/lines/5/footnote/previous", Value::Null),
        ("/response/lines/3/footnote/next", json!([1, 0])),
        ("/response/lines/5/footnote/next", json!([1, 1])),
        ("/response/lines/2/footnote/next", json!([1, 1])),
        ("/response/lines/1/footnote/rule/length", json!(0)),
        ("/response/lines/1/footnote/rule/y", json!(20)),
        ("/response/lines/1/footnote/rule", Value::Null),
        (
            "/response/lines/2/footnote/rule",
            json!({"x":0,"y":15,"length":10,"thickness":1}),
        ),
    ] {
        let mut message = valid.clone();
        let status = if path.is_empty() {
            0
        } else {
            *message.pointer_mut(path).expect("field") = replacement;
            2
        };
        let mut command = conformance();
        command.arg("validate");
        let answer = output_with_stdin(command, "note-links", format!("{message}\n").as_bytes())
            .expect("response validation");
        assert_eq!(
            answer.status.code(),
            Some(status),
            "{path}: {}",
            utf8(&answer.stderr)
        );
    }
}

#[test]
fn wire_document_refuses_a_footnote_too_deep_for_an_empty_column_and_continues() {
    let empty = page_request("horizontal-tb", [8, 4, 1, 1], [4, 0]);
    let mut request = empty.clone();
    request["blocks"] = json!([one_cell("p")]);
    request["notes"] = json!([footnote("large", "p", 1)]);
    let refused = document_message("overflow", "request", &request);
    let kept = document_message("after", "request", &empty);
    let output = document_exchange("note-refusal", format!("{refused}\n{kept}\n").as_bytes())
        .expect("compare refusals");
    let refusal =
        json!({"refusal":{"block_id":"large","code":"layout.footnote-does-not-fit","range":[0,3]}});
    let answer = json!({"grid":{"width":32,"height":8,"line_extent":32},"spreads":[],"lines":[],"diagnostics":[]});
    let before = document_message("overflow", "response", &refusal);
    let after = document_message("after", "response", &answer);
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(utf8(&output.stdout), format!("{before}\n{after}\n"));
    let mut check = conformance();
    check.arg("validate");
    let validated =
        output_with_stdin(check, "note-refusal", &output.stdout).expect("validate refusal");
    assert!(validated.status.success(), "{}", utf8(&validated.stderr));
}

#[test]
fn wire_document_checks_footnote_references_before_composition() {
    let empty = page_request("horizontal-tb", [8, 4, 4, 1], [4, 0]);
    let good = document_message("good", "request", &empty);
    let first = document_message(
        "good",
        "response",
        &json!({
           "grid":{"width":32,"height":44,"line_extent":32},"spreads":[],"lines":[],"diagnostics":[]
        }),
    );
    let bad = "a footnote must reference the start of a body cluster";
    let duplicate = "duplicate block identifier";
    for (id, target, offset, expected) in [
        ("note", "missing", 0, bad),
        ("note", "note", 0, bad),
        ("note", "p", 1, bad),
        ("note", "p", 3, bad),
        ("p", "p", 0, duplicate),
        ("p", "missing", 1, duplicate),
        ("later", "missing", 1, duplicate),
    ] {
        let mut body = empty.clone();
        body["blocks"] = json!([one_cell("p")]);
        body["notes"] = json!([footnote(id, target, 1)]);
        body["notes"][0]["anchor"]["offset"] = json!(offset);
        if id == "later" {
            body["notes"] = json!([footnote(id, target, 1), footnote(id, "p", 1)]);
        }
        let invalid = document_message("bad", "request", &body);
        let bytes = format!("{good}\n{invalid}\n{good}\n");
        let output = document_exchange("invalid-note", bytes.as_bytes()).expect("same first error");
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(utf8(&output.stdout), format!("{first}\n"));
        assert_eq!(utf8(&output.stderr), format!("jlreq: {expected}\n"));
    }
}

fn illustrated_page(mode: &str, columns: i32, depth: i32) -> Value {
    let mut request = page_request(mode, [8, 4, 10, columns], [4, 8]);
    let Some(fields) = request.as_object_mut() else {
        return Value::Null;
    };
    fields.insert(
        "blocks".into(),
        Value::Array((0..12).map(|i| one_cell(&format!("p{i}"))).collect()),
    );
    fields.insert(
        "illustrations".into(),
        json!([{
            "id":"plate","anchor":{"block_id":"p5","offset":0},"size":{"inline":16,"block":depth}
        }]),
    );
    request
}

#[test]
fn wire_document_places_the_illustration_before_moving_its_anchor() {
    for (mode, columns, depth, kind, index, page, column, x, y, mark_page, mark_column) in [
        (
            "horizontal-tb",
            1,
            20,
            "after-reference",
            6,
            1,
            0,
            8,
            72,
            1,
            0,
        ),
        ("horizontal-tb", 1, 65, "column-foot", 4, 1, 0, 8, 51, 2, 0),
        ("horizontal-tb", 1, 66, "column-foot", 4, 1, 0, 8, 50, 2, 0),
        ("horizontal-tb", 1, 67, "next-column", 10, 2, 0, 8, 0, 1, 0),
        ("horizontal-tb", 2, 66, "column-foot", 4, 1, 0, 8, 50, 1, 1),
        ("horizontal-tb", 2, 67, "next-column", 10, 1, 1, 48, 0, 1, 0),
        ("vertical-rl", 1, 66, "column-foot", 4, 1, 0, 0, 8, 2, 0),
        ("vertical-rl", 2, 67, "next-column", 10, 1, 1, 49, 48, 1, 0),
    ] {
        let request = illustrated_page(mode, columns, depth);
        let result = document_body("relative-figure", &request).expect("position an illustration");
        let lines = result["lines"].as_array().expect("rows");
        assert_eq!(lines.len(), 13);
        assert_eq!(
            result["lines"][index],
            json!({"block_id":"plate","page":page,"column":column,"x":x,"y":y,
                "illustration":{"anchor":{"block_id":"p5","offset":0},"size":{"inline":16,"block":depth},"placement":kind}
            })
        );
        let text = lines
            .iter()
            .filter(|l| l.get("line").is_some())
            .collect::<Vec<_>>();
        for (n, row) in text.iter().enumerate() {
            assert_eq!(row["block_id"], format!("p{n}"));
            assert_eq!(row["line"]["range"], json!([0, 3]));
        }
        let mark = text.get(5).expect("mark");
        assert_eq!(mark["page"], mark_page);
        assert_eq!(mark["column"], mark_column);
        let valid = document_message("relative-figure", "response", &result);
        let mut command = conformance();
        command.arg("validate");
        let checked = output_with_stdin(command, "figure", format!("{valid}\n").as_bytes())
            .expect("validate");
        assert!(checked.status.success(), "{}", utf8(&checked.stderr));
    }
}

#[test]
fn wire_document_honors_custom_illustration_weights_and_refuses_an_oversize_item() {
    let mut request = illustrated_page("horizontal-tb", 1, 67);
    request["illustrations"][0]["weight"] = json!([1, 1]);
    let result = document_body("equal-weight", &request).expect("custom threshold");
    assert_eq!(
        result["lines"][4]["illustration"]["placement"],
        "column-foot"
    );
    let answer = document_body("too-deep", &illustrated_page("horizontal-tb", 1, 117))
        .expect("refuse an oversize figure");
    assert_eq!(
        answer,
        json!({"refusal":{"block_id":"plate","code":"layout.illustration-does-not-fit","range":[0,0]}})
    );
}

#[test]
fn wire_document_reports_the_first_oversize_illustration_before_paged_block_refusals() {
    let mut split = wrap_paragraph(2);
    split["text"]["constructs"] = json!([{"kind":"formula","range":[0,6]}]);
    split["text"]["breaks"][0]["kind"] = json!("mandatory");
    let mut title = heading_block(2, false);
    title["column_span"] = json!(2);
    let picture = |id, inline, block| json!({"id":id,"anchor":{"block_id":"p","offset":0},"size":{"inline":inline,"block":block}});
    let fits = picture("fits", 32, 92);
    let wide = picture("wide", 33, 92);
    let deep = picture("deep", 32, 93);
    let refused = |id| json!({"refusal":{"block_id":id,"code":"layout.illustration-does-not-fit","range":[0,0]}});
    let mut request = page_request("horizontal-tb", [8, 4, 8, 1], [4, 0]);
    request["blocks"] = json!([split]);
    request["illustrations"] = json!([fits]);
    assert_eq!(
        document_body("fits", &request).expect("fits response"),
        json!({"refusal":{"block_id":"p","code":"input.break-inside-construct","range":[3,3]}})
    );
    request["illustrations"] = json!([fits, wide, deep]);
    assert_eq!(
        document_body("wide", &request).expect("wide response"),
        refused("wide")
    );
    request["writing_mode"] = json!("vertical-rl");
    request["illustrations"] = json!([fits, deep, wide]);
    assert_eq!(
        document_body("deep", &request).expect("deep response"),
        refused("deep")
    );
    request["blocks"] = json!([title, one_cell("p")]);
    assert_eq!(
        document_body("span", &request).expect("span response"),
        refused("deep")
    );
    request["blocks"][1]["text"]["tab_stops"] = json!([{"position":32,"alignment":"end"}]);
    check_diagnostic(
        "invalid-before-illustration",
        &document_message("invalid", "request", &request).to_string(),
        "input.tab-stop-outside-line: tab stops must be inside the line extent",
    )
    .expect("invalid tab precedes illustration refusal");
}

#[test]
fn wire_document_tables_match_the_four_pages_of_figure_300() {
    let mut request = page_request("vertical-rl", [8, 4, 4, 1], [0, 0]);
    request["blocks"] = Value::Array((0..45).map(|i| one_cell(&format!("p{i}"))).collect());
    let mark = json!({"block_id":"p43","offset":0});
    request["tables"] = json!([{"id":"chronology","anchor":mark,"inline":32,"caption":[4,4],"header":[4,4],"rows":vec![8;12]}]);
    let result = document_body("figure-300", &request).expect("two vertical spreads");
    let lines = result["lines"].as_array().expect("ordered lines");
    assert_eq!(lines.len(), 49);
    for (index, page, caption, header, start, end, x, depth, previous, next) in [
        (44, 12, true, true, 0, 2, 0, 32, Value::Null, json!([13, 0])),
        (
            45,
            13,
            false,
            false,
            2,
            6,
            0,
            32,
            json!([12, 0]),
            json!([14, 0]),
        ),
        (
            46,
            14,
            false,
            true,
            6,
            9,
            0,
            32,
            json!([13, 0]),
            json!([15, 0]),
        ),
        (
            47,
            15,
            false,
            false,
            9,
            12,
            8,
            24,
            json!([14, 0]),
            Value::Null,
        ),
    ] {
        assert_eq!(
            result["lines"][index],
            json!({
                "block_id":"chronology","page":page,"column":0,"x":x,"y":0,
                "table":{"anchor":mark,"caption":caption,"header":header,"rows":[start,end],
                    "size":{"inline":32,"block":depth},"leading_rule":true,"trailing_rule":page==15,
                    "previous":previous,"next":next}
            })
        );
    }
    assert_eq!(result["lines"][48]["block_id"], "p44");
    assert_eq!(result["lines"][48]["page"], 15);
    assert_eq!(result["lines"][48]["x"], 0);
    assert_eq!(result["spreads"][7]["pages"][0]["number"], 14);
    assert_eq!(result["spreads"][7]["pages"][1]["number"], 15);
    let answer = document_message("figure-300", "response", &result);
    let mut command = conformance();
    command.arg("validate");
    let checked = output_with_stdin(command, "table", format!("{answer}\n").as_bytes())
        .expect("validate table");
    assert!(checked.status.success(), "{}", utf8(&checked.stderr));
}

#[test]
fn wire_document_tables_preserve_inseparable_groups_and_report_a_failed_continuation() {
    let anchor = json!({"block_id":"a","offset":0});
    for (mode, explicit) in [("horizontal-tb", false), ("vertical-rl", true)] {
        let mut request = page_request(mode, [8, 4, 3, 2], [4, 8]);
        request["blocks"] = json!([one_cell("a"), one_cell("b")]);
        request["tables"] = json!([{"id":"t","anchor":anchor,"inline":32,"caption":[4,3],"header":[4,4],
            "rows":[10,10,9,16,7],"gap":1,"split_rule":"both"}]);
        if explicit {
            request["tables"][0]["repeat_header"] = json!("every");
        }
        let result = document_body("tabular", &request).expect("measured row groups");
        for (i, page, column, first, end, depth) in [
            (1, 1, 1, 0, 1, 25),
            (2, 2, 0, 1, 3, 27),
            (3, 2, 1, 3, 5, 31),
        ] {
            let item = &result["lines"][i];
            assert_eq!(item["page"], page);
            assert_eq!(item["column"], column);
            assert_eq!(item["table"]["rows"], json!([first, end]));
            assert_eq!(item["table"]["header"], true);
            assert_eq!(item["table"]["trailing_rule"], true);
            assert_eq!(item["table"]["size"]["block"], depth);
        }
        assert_eq!(result["lines"][4]["block_id"], "b");
        assert_eq!(result["lines"][4]["page"], 3);
        request["tables"][0]["rows"] = json!([10, 25]);
        let refused = document_body("oversize-table", &request).expect("refuse complete table");
        assert_eq!(
            refused,
            json!({"refusal":{"block_id":"t","code":"layout.table-does-not-fit","range":[0,0]}})
        );
    }
}

#[test]
fn wire_document_combines_a_note_illustration_and_table_at_the_same_mark() {
    let mut request = page_request("horizontal-tb", [8, 4, 6, 1], [4, 8]);
    request["blocks"] = json!([one_cell("a"), one_cell("b")]);
    let mark = json!({"block_id":"a","offset":0});
    request["notes"] = json!([footnote("note", "a", 1)]);
    request["illustrations"] =
        json!([{"id":"plate","anchor":mark,"size":{"inline":16,"block":20}}]);
    request["tables"] =
        json!([{"id":"table","anchor":mark,"inline":32,"rows":[12,12,12],"header":[4]}]);
    let result = document_body("same-mark", &request).expect("shared column");
    let lines = result["lines"].as_array().expect("every element");
    let positions = lines
        .iter()
        .map(|row| json!([row["block_id"], row["page"], row["x"], row["y"]]))
        .collect::<Vec<_>>();
    assert_eq!(
        Value::Array(positions),
        json!([
            ["a", 1, 0, 0],
            ["plate", 1, 8, 12],
            ["table", 1, 0, 36],
            ["note", 1, 2, 62],
            ["table", 2, 0, 0],
            ["b", 2, 0, 36]
        ])
    );
    assert_eq!(lines[1]["illustration"]["placement"], "after-reference");
    assert_eq!(lines[2]["table"]["rows"], json!([0, 1]));
    assert_eq!(lines[2]["table"]["next"], json!([2, 0]));
    assert_eq!(
        lines[3]["footnote"]["rule"],
        json!({"x":0,"y":57,"length":10,"thickness":1})
    );
    assert_eq!(lines[4]["table"]["previous"], json!([1, 0]));
    assert_eq!(lines[4]["table"]["rows"], json!([1, 3]));
    let answer = document_message("mixed", "response", &result);
    let mut command = conformance();
    command.arg("validate");
    let checked =
        output_with_stdin(command, "combined", format!("{answer}\n").as_bytes()).expect("validate");
    assert!(checked.status.success(), "{}", utf8(&checked.stderr));
    request["tables"][0]["rows"] = json!([12, 68]);
    assert_eq!(
        document_body("reject-whole", &request).expect("refusal"),
        json!({"refusal":{"block_id":"table","code":"layout.table-does-not-fit","range":[0,0]}})
    );
}

#[test]
fn wire_document_combines_heading_footnote_carry_and_an_illustration() {
    for (columns, page, col, left) in [(1, 2, 0, 0), (2, 1, 1, 40)] {
        let mut request = page_request("horizontal-tb", [8, 4, 6, columns], [4, 8]);
        request["blocks"] = json!([heading_block(2, false), one_cell("a"), one_cell("b")]);
        request["notes"] = json!([footnote("note", "a", 4)]);
        request["illustrations"] = json!([{"id":"plate","anchor":{"block_id":"b","offset":0},"size":{"inline":16,"block":20}}]);
        let result = document_body("after-heading", &request).expect("all marks");
        let lines = result["lines"].as_array().expect("all positions");
        let positions = lines
            .iter()
            .map(|row| {
                json!([
                    row["block_id"],
                    row["page"],
                    row["column"],
                    row["x"],
                    row["y"]
                ])
            })
            .collect::<Vec<_>>();
        assert_eq!(
            Value::Array(positions),
            json!([
                ["heading", 1, 0, 0, 6],
                ["a", 1, 0, 0, 24],
                ["note", 1, 0, 2, 44],
                ["note", 1, 0, 2, 53],
                ["note", 1, 0, 2, 62],
                ["b", page, col, left, 0],
                ["plate", page, col, left + 8, 12],
                ["note", page, col, left + 2, 62]
            ])
        );
        assert_eq!(lines[4]["footnote"]["next"], json!([page, col]));
        assert_eq!(lines[7]["footnote"]["previous"], json!([1, 0]));
        assert_eq!(lines[7]["line"]["range"], json!([9, 12]));
    }
}

#[test]
fn wire_document_preserves_the_weighted_figure_boundary_after_a_heading() {
    for (mode, cols, depth, weights, placement, position, mark) in [
        (
            "horizontal-tb",
            1,
            66,
            [2, 1],
            "column-foot",
            [1, 0, 8, 50],
            [2, 0],
        ),
        (
            "horizontal-tb",
            1,
            67,
            [2, 1],
            "next-column",
            [2, 0, 8, 0],
            [1, 0],
        ),
        (
            "horizontal-tb",
            2,
            67,
            [1, 1],
            "column-foot",
            [1, 0, 8, 49],
            [1, 1],
        ),
        (
            "vertical-rl",
            1,
            66,
            [2, 1],
            "column-foot",
            [1, 0, 0, 8],
            [2, 0],
        ),
    ] {
        let mut request = illustrated_page(mode, cols, depth);
        let mut blocks = vec![heading_block(2, false)];
        blocks.extend((0..10).map(|i| one_cell(&format!("p{i}"))));
        request["blocks"] = Value::Array(blocks);
        request["illustrations"][0]["anchor"]["block_id"] = json!("p3");
        request["illustrations"][0]["weight"] = json!(weights);
        let answer = document_body("weighted-with-heading", &request).expect("place the picture");
        let rows = answer["lines"].as_array().expect("full layout");
        assert_eq!(rows.len(), 12);
        let plate = rows
            .iter()
            .find(|r| r["block_id"] == "plate")
            .expect("plate");
        assert_eq!(plate["illustration"]["placement"], placement);
        assert_eq!(
            json!([plate["page"], plate["column"], plate["x"], plate["y"]]),
            json!(position)
        );
        let text = rows
            .iter()
            .filter(|r| r["line"].is_object())
            .collect::<Vec<_>>();
        assert_eq!(text[0]["block_id"], "heading");
        for (i, line) in text.iter().skip(1).enumerate() {
            assert_eq!(line["block_id"], format!("p{i}"));
        }
        assert_eq!(json!([text[4]["page"], text[4]["column"]]), json!(mark));
    }
}

fn wrap_paragraph(count: usize) -> Value {
    let text = "日".repeat(count);
    let starts = text.char_indices().map(|(i, _)| i);
    let clusters = starts
        .clone()
        .zip(starts.clone().skip(1).chain([text.len()]))
        .map(|(a, b)| json!({"range":[a,b],"advance":8}))
        .collect::<Vec<_>>();
    let breaks = starts
        .skip(1)
        .map(|i| json!({"offset":i,"kind":"allowed"}))
        .collect::<Vec<_>>();
    measured_block(
        "p",
        &json!({
            "source":text,"size":{"inline":8,"block":8},"frame":"full-em",
            "clusters":clusters,"breaks":breaks,"alignment":"justify"
        }),
    )
}

#[test]
fn wire_document_wraps_only_the_lines_that_intersect_the_illustration() {
    for (mode, side, graphic, body) in [
        (
            "horizontal-tb",
            "inline-start",
            (0, 12),
            [(0, 0), (16, 12), (16, 24), (0, 36)],
        ),
        (
            "horizontal-tb",
            "inline-end",
            (24, 12),
            [(0, 0), (0, 12), (0, 24), (0, 36)],
        ),
        (
            "vertical-rl",
            "inline-start",
            (12, 0),
            [(36, 0), (24, 16), (12, 16), (0, 0)],
        ),
        (
            "vertical-rl",
            "inline-end",
            (12, 24),
            [(36, 0), (24, 0), (12, 0), (0, 0)],
        ),
    ] {
        let mut request = page_request(mode, [8, 4, 4, 1], [4, 0]);
        request["blocks"] = json!([wrap_paragraph(12)]);
        request["illustrations"] = json!([{
            "id":"graphic","anchor":{"block_id":"p","offset":12},"size":{"inline":8,"block":20},
            "wrap":{"side":side,"gap":8,"minimum_cells":2}
        }]);
        let answer = document_body("wrapped", &request).expect("four rows beside the illustration");
        assert_eq!(answer["diagnostics"], json!([]));
        assert_eq!(
            answer["spreads"][0]["pages"][0]["columns"][0]["lines"],
            json!([0, 5])
        );
        let lines = answer["lines"].as_array().expect("rows");
        assert_eq!(lines.len(), 5);
        assert_eq!(
            lines[1],
            json!({
                "block_id":"graphic","page":1,"column":0,"x":graphic.0,"y":graphic.1,
                "illustration":{"anchor":{"block_id":"p","offset":12},"placement":side,"size":{"inline":8,"block":20}}
            })
        );
        for (((row, range), measure), (x, y)) in [0, 2, 3, 4]
            .into_iter()
            .zip([[0, 12], [12, 18], [18, 24], [24, 36]])
            .zip([32, 16, 16, 32])
            .zip(body)
        {
            assert_eq!(lines[row]["line"]["range"], json!(range));
            assert_eq!(lines[row]["measure"], measure);
            assert_eq!(lines[row]["x"], x);
            assert_eq!(lines[row]["y"], y);
        }
    }
}

#[test]
fn wire_document_keeps_illustrations_on_their_paragraph_across_empty_sources() {
    let mut request = page_request("horizontal-tb", [8, 4, 4, 2], [0, 8]);
    let paragraphs = [("a", 2), ("empty", 0), ("b", 2), ("c", 4), ("d", 4)].map(|(id, n)| {
        let mut item = wrap_paragraph(n);
        item["id"] = json!(id);
        item
    });
    request["blocks"] = json!(paragraphs);
    request["illustrations"] = json!([
        {"id":"last","anchor":{"block_id":"c","offset":0},"size":{"inline":8,"block":16},
         "wrap":{"side":"inline-end","gap":8,"minimum_cells":2}},
        {"id":"first","anchor":{"block_id":"a","offset":0},"size":{"inline":8,"block":16},
         "wrap":{"side":"inline-start","gap":8,"minimum_cells":2}}
    ]);
    let answer = document_body("sequence", &request).expect("consecutive paragraphs");
    assert_eq!(answer["diagnostics"], json!([]));
    assert_eq!(
        answer["spreads"][0]["pages"][0]["columns"],
        json!([
            {"index":0,"lines":[0,6]},{"index":1,"lines":[6,7]}
        ])
    );
    let lines = answer["lines"].as_array().expect("rows");
    assert_eq!(lines.len(), 7);
    for (row, (id, x, y)) in lines.iter().zip([
        ("first", 0, 0),
        ("a", 16, 0),
        ("b", 16, 8),
        ("last", 24, 16),
        ("c", 0, 16),
        ("c", 0, 24),
        ("d", 40, 0),
    ]) {
        assert_eq!(row["block_id"], id);
        assert_eq!(row["x"], x);
        assert_eq!(row["y"], y);
    }
    for ((index, measure), range) in [(1, 16), (2, 16), (4, 16), (5, 16), (6, 32)]
        .into_iter()
        .zip([[0, 6], [0, 6], [0, 6], [6, 12], [0, 12]])
    {
        assert_eq!(lines[index]["measure"], measure);
        assert_eq!(lines[index]["line"]["range"], json!(range));
    }
}

#[test]
fn wire_document_charges_the_line_limit_before_utf8_even_without_lf() {
    let message = empty_request(b"limit");
    let expected =
        document_exchange("budget-prefix", &message).expect("the engines read the input");
    assert_eq!(expected.status.code(), Some(0));
    let exact = vec![b' '; 1_048_576];
    let ok = [exact.as_slice(), b"\n", &message, &exact].concat();
    let output = document_exchange("exact-line", &ok).expect("the engines read the input");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(output.stdout, expected.stdout);
    assert_eq!(output.stderr, Vec::<u8>::new());
    for suffix in [b" ".as_slice(), b"\r\n", b"\xff", b"\xff\n"] {
        let over = [message.as_slice(), &exact, suffix].concat();
        let error = document_exchange("long-line", &over).expect("the engines read the input");
        assert_eq!(error.status.code(), Some(2), "{suffix:?}");
        assert_eq!(error.stdout, expected.stdout, "{suffix:?}");
        assert_eq!(
            utf8(&error.stderr),
            "jlreq: input message exceeds the 1048576 byte line limit\n"
        );
    }
}

#[test]
fn wire_counts_nonblank_messages_before_parsing_the_last_json_text() {
    let request = document_message(
        "limit",
        "request",
        &json!({"writing_mode":"horizontal-tb","line_extent":8,"blocks":[]}),
    );
    let line = format!("{request}\n");
    let expected = output_with_stdin(wire_engine(), "single-message", line.as_bytes())
        .expect("the engine answers a valid document");
    assert_eq!(expected.status.code(), Some(0));
    let mut input = format!("\t \r\n\n{}", line.repeat(200_000));
    input.push_str("\t \r\n\n{");
    let output = output_with_stdin(wire_engine(), "message-limit", input.as_bytes())
        .expect("the engine reaches the message limit");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        utf8(&output.stderr),
        "jlreq: input exceeds the 200000 message limit\n"
    );
    assert_ne!(expected.stdout, Vec::<u8>::new());
    let mut replies = output.stdout.chunks_exact(expected.stdout.len());
    assert_eq!(replies.remainder(), b"");
    assert_eq!(replies.len(), 200_000);
    assert!(replies.all(|reply| reply == expected.stdout));
}

#[test]
fn wire_document_checks_syntax_before_repeated_decoded_names() {
    let first = empty_request(b"before");
    let sent = document_exchange("json-prefix", &first).expect("the engines answer");
    assert_eq!(sent.status.code(), Some(0));
    let invalid = "invalid JSON";
    let repeated = "object key appears more than once";
    let object = r#"{"日":0,"\u65e5":1}"#;
    let accepted_depth = format!("{}{object}{}", "[".repeat(126), "]".repeat(126));
    let too_deep = format!("[{accepted_depth}]");
    for (line, expected) in [
        ("\u{3000}", invalid),
        (r#"{"a":0,"a":true,}"#, invalid),
        (r#"{"x":0,"x":1} {}"#, invalid),
        (r#"["\ud83d"]"#, invalid),
        (r#"{"a":{"a":0,"\u0061":false}}"#, repeated),
        (r#"{"x":"ok","x":null}"#, repeated),
        (r#"{"🀄":1,"\uD83C\uDC04":2}"#, repeated),
        (object, repeated),
        (&accepted_depth, repeated),
        (&too_deep, invalid),
    ] {
        let input = [first.as_slice(), b"\t\r\n", line.as_bytes(), b"\n", &first].concat();
        let output = document_exchange("json-record", &input).expect("the engines read the stream");
        assert_eq!(output.status.code(), Some(2), "{line}");
        assert_eq!(output.stdout, sent.stdout, "{line}");
        assert_eq!(
            utf8(&output.stderr),
            format!("jlreq: line 3: {expected}\n"),
            "{line}"
        );
    }
}

#[test]
fn wire_document_checks_number_syntax_then_duplicate_keys_then_integer_values() {
    let integer = "expected a protocol integer";
    let repeated = "object key appears more than once";
    let syntax = "invalid JSON";
    for (body, reason) in [
        (r#"{"x":1.0,"x":2}"#, repeated),
        (r#"{"x":null,"x":1e999999}"#, repeated),
        (r#"{"x":1,"x":1e+}"#, syntax),
        (r#"{"x":1,"x":-01}"#, syntax),
        (r#"{"x":1,"x":1.}"#, syntax),
        (r#"{"x":-2.00e+3}"#, integer),
        ("1e-2", integer),
        ("1E+300000", integer),
        ("9223372036854775808", integer),
        ("-9223372036854775809", integer),
        ("-0.0", integer),
        ("[1-0]", syntax),
    ] {
        let output = document_exchange("number-order", body.as_bytes()).expect("the engines run");
        assert_eq!(output.status.code(), Some(2), "{body}");
        assert_eq!(output.stdout, Vec::<u8>::new());
        assert_eq!(
            utf8(&output.stderr),
            format!("jlreq: line 1: {reason}\n"),
            "{body}"
        );
    }
}

#[test]
fn wire_document_normalizes_negative_zero_only_outside_strings() {
    let mut request = page_request("horizontal-tb", [8, 4, 4, 1], [0, 0]);
    request["blocks"] = json!([one_cell("x-0")]);
    let positive = document_message("1e99 \"-0", "request", &request).to_string();
    let negative = positive.replace(r#""column_gap":0"#, r#""column_gap":-0"#);
    assert_ne!(positive, negative);
    let base = document_exchange("zero", positive.as_bytes()).expect("the engines run");
    let signed = document_exchange("negative-zero", negative.as_bytes()).expect("the engines run");
    assert_eq!(base.status.code(), Some(0), "{}", utf8(&base.stderr));
    assert_eq!(signed.status.code(), Some(0), "{}", utf8(&signed.stderr));
    assert_eq!(base.stdout, signed.stdout);
    assert_eq!(base.stderr, signed.stderr);
}

#[test]
fn wire_document_keeps_a_boundary_before_an_actual_nul() {
    let text = json!({
        "source":"a\0", "size":{"inline":1000,"block":1000}, "frame":"full-em",
        "clusters":[{"range":[0,1],"advance":1000},{"range":[1,2],"advance":1000}],
        "breaks":[{"offset":1,"kind":"mandatory"}]
    });
    let block = measured_block("p", &text);
    let request = json!({"writing_mode":"horizontal-tb","line_extent":1000,"blocks":[block]});
    let response = document_body("nul-boundary", &request).expect("two independent characters");
    assert_eq!(response["lines"][0]["line"]["range"], json!([0, 1]));
    assert_eq!(response["lines"][1]["line"]["range"], json!([1, 2]));
}

#[test]
fn wire_document_keeps_nul_in_an_unlisted_proportional_cluster() {
    for (setting, advance) in [("by-frame", 1250), ("ideographic", 1000)] {
        let text = json!({
            "source":"日、\0日","size":{"inline":1000,"block":1000},"frame":"proportional",
            "clusters":[{"range":[0,3],"advance":1000},{"range":[3,7],"advance":1000},{"range":[7,10],"advance":1000}],
            "breaks":[{"offset":3,"kind":"allowed"},{"offset":7,"kind":"allowed"}],
            "style":{"classification.unlisted_code_point": setting}
        });
        let request = json!({"writing_mode":"horizontal-tb","line_extent":6000,"blocks":[measured_block("p",&text)]});
        let response = document_body("unlisted-nul", &request).expect("one proportional cluster");
        let members = &response["lines"][0]["line"]["clusters"];
        assert_eq!(members[1]["range"], json!([3, 7]));
        assert_eq!(members[0]["advance"], advance);
        assert_eq!(members[1]["advance"], advance);
        assert_eq!(members[2]["advance"], 1000);
    }
}

#[test]
fn wire_document_uses_the_declared_class_for_long_unlisted_clusters() {
    for (setting, advance) in [("by-frame", 1250), ("ideographic", 1000)] {
        let text = json!({
            "source":"日abc日","size":{"inline":1000,"block":1000},"frame":"proportional",
            "clusters":[{"range":[0,3],"advance":1000},{"range":[3,6],"advance":1000},{"range":[6,9],"advance":1000}],
            "breaks":[{"offset":3,"kind":"allowed"},{"offset":6,"kind":"allowed"}],
            "style":{"classification.unlisted_code_point": setting}
        });
        let request = json!({"writing_mode":"horizontal-tb","line_extent":6000,"blocks":[measured_block("p",&text)]});
        let response =
            document_body("unlisted-triple", &request).expect("one proportional cluster");
        let members = &response["lines"][0]["line"]["clusters"];
        assert_eq!(members[1]["range"], json!([3, 6]));
        assert_eq!(members[0]["advance"], advance);
        assert_eq!(members[1]["advance"], advance);
        assert_eq!(members[2]["advance"], 1000);
    }
}

fn check_record_failure(label: &str, line: &str, reason: &str) -> io::Result<()> {
    check_diagnostic(label, line, &format!("line 3: {reason}"))
}

fn check_diagnostic(label: &str, line: &str, reason: &str) -> io::Result<()> {
    let first = empty_request(b"before");
    let expected = concat!(
        r#"{"id":"before","protocol":"jlreq.conformance.paragraph/1","response":{"diagnostics":[],"lines":[]},"spec":"jlreq-2020-08-11+unicode-17.0.0"}"#,
        "\n"
    );
    let input = [first.as_slice(), b"\t\r\n", line.as_bytes(), b"\n", &first].concat();
    let output = document_exchange(label, &input)?;
    if output.status.code() != Some(2)
        || utf8(&output.stdout) != expected
        || utf8(&output.stderr) != format!("jlreq: {reason}\n")
    {
        return Err(io::Error::other(format!(
            "expected {reason} for {line}, got {output:?}"
        )));
    }
    Ok(())
}

#[test]
fn wire_document_rejects_unsupported_names_on_complete_requests() -> io::Result<()> {
    let paragraph = parse_json(&utf8(&empty_request(b"paragraph")))?;
    let document = document_message(
        "page",
        "request",
        &page_request("horizontal-tb", [8, 19, 40, 2], [4, 16]),
    );
    for (mut request, names) in [
        (
            paragraph,
            ["jlreq.conformance/1", "jlreq.conformance.paragraph/2"],
        ),
        (
            document,
            ["jlreq.conformance/2", "jlreq.conformance.document/2"],
        ),
    ] {
        for name in names {
            request["protocol"] = json!(name);
            check_record_failure("bad-protocol", &request.to_string(), "unsupported protocol")?;
        }
    }
    Ok(())
}

#[test]
fn wire_document_checks_the_envelope_in_field_order() -> io::Result<()> {
    let version = "unsupported protocol";
    let spec = "unsupported specification";
    let id = "id must be a non-empty string";
    let missing = "request is required";
    let body = "request must be an object";
    let unknown = "unexpected envelope field";
    let metadata = "expected and rules must occur together";
    for (raw, reason) in [
        ("null", "message must be an object"),
        ("[]", "message must be an object"),
        ("{}", version),
        (r#"{"spec":"old","protocol":"unknown"}"#, version),
        (r#"{"protocol":1,"spec":"old"}"#, version),
        (
            r#"{"id":0,"protocol":"jlreq.conformance.paragraph/1"}"#,
            spec,
        ),
        (
            r#"{"protocol":"jlreq.conformance.document/1","spec":null,"id":""}"#,
            spec,
        ),
    ] {
        check_record_failure("bad-header", raw, reason)?;
    }
    let header =
        r#""protocol":"jlreq.conformance.document/1","spec":"jlreq-2020-08-11+unicode-17.0.0""#;
    for (fields, reason) in [
        (r#""request":{}"#, id),
        (r#""id":false"#, id),
        (r#""id":"","response":null"#, id),
        (r#""id":"p","extra":false"#, missing),
        (r#""response":{},"id":"p""#, missing),
        (r#""id":"p","request":[],"extra":null"#, body),
        (
            r#""expected":{},"extra":false,"request":{},"id":"p""#,
            unknown,
        ),
        (r#""id":"p","request":{},"response":false"#, unknown),
        (r#""id":"p","request":{},"expected":{}"#, metadata),
        (r#""rules":["rule"],"request":{},"id":"p""#, metadata),
    ] {
        check_record_failure("bad-header", &format!("{{{header},{fields}}}"), reason)?;
        check_record_failure("bad-header", &format!("{{{fields},{header}}}"), reason)?;
    }
    Ok(())
}

#[test]
fn wire_document_checks_mixed_suite_metadata_without_copying_the_answer() {
    let mut replies = Vec::new();
    let suite = include_str!("../suite.ndjson");
    for raw in suite.lines() {
        let record = parse_json(raw).expect("published suite record");
        let answer = json!({
            "id": record["id"], "spec": record["spec"], "protocol": record["protocol"],
            "response": record["expected"],
        });
        replies.extend_from_slice(format!("{answer}\n").as_bytes());
    }
    assert_eq!(suite.lines().count(), 729);
    assert_eq!(published::paragraphs().expect("paragraph cases").len(), 233);
    let output = document_exchange("mixed-records", suite.as_bytes()).expect("complete suite");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(output.stderr, Vec::<u8>::new());
    assert_eq!(utf8(&output.stdout), utf8(&replies));

    let input = empty_request(b"probe");
    let mut probe = parse_json(&utf8(&input)).expect("empty paragraph");
    probe["rules"] = json!(["sample"]);
    probe["expected"] = json!({"refusal":{"code":"input.break-inside-construct","range":[0,0]}});
    let full =
        document_exchange("stale", probe.to_string().as_bytes()).expect("valid stale answer");
    let plain = document_exchange("plain", &input).expect("unadorned request");
    assert_eq!(full.status.code(), Some(0));
    assert_eq!(full.stdout, plain.stdout);
    assert_eq!(full.stderr, Vec::<u8>::new());
}

#[test]
fn wire_document_checks_paragraph_suite_rules_and_response_shapes() -> io::Result<()> {
    let mut record = parse_json(&utf8(&empty_request(b"case")))?;
    record["expected"] = Value::Null;
    for rules in [
        Value::Null,
        json!([]),
        json!([""]),
        json!(["a", "a"]),
        json!(["a", 1]),
    ] {
        record["rules"] = rules;
        check_record_failure("bad-metadata", &record.to_string(), "invalid suite rules")?;
    }
    record["rules"] = json!(["a", "b"]);
    for response in [
        Value::Null,
        json!({}),
        json!({"lines":[],"diagnostics":[],"extra":false}),
        json!({"lines":[{}],"diagnostics":[]}),
        json!({"lines":[],"diagnostics":[{"code":"c","severity":"warn","jlreq":"r","range":null}]}),
        json!({"refusal":{"code":"input.break-inside-construct","range":[2,1]}}),
        json!({"refusal":{"code":"unknown","range":[0,0]}}),
    ] {
        record["expected"] = response;
        check_record_failure(
            "bad-metadata",
            &record.to_string(),
            "invalid expected response",
        )?;
    }
    Ok(())
}

#[test]
fn wire_document_requires_a_zero_start_for_recorded_paragraph_limits() -> io::Result<()> {
    let request = empty_request(b"check");
    let mut record = parse_json(&utf8(&request))?;
    record["rules"] = json!(["check"]);
    let plain = document_exchange("ordinary", &request)?;
    if plain.status.code() != Some(0) {
        return Err(io::Error::other(format!("ordinary paragraph: {plain:?}")));
    }
    for code in [
        "compose.construct-limit",
        "compose.tab-stop-limit",
        "compose.transition-limit",
    ] {
        record["expected"] = json!({"refusal":{"code":code,"range":[0,3]}});
        let valid = record.to_string();
        record["expected"]["refusal"]["range"] = json!([0, 0]);
        let empty = record.to_string();
        for range in [[1, 3], [0, -1]] {
            record["expected"]["refusal"]["range"] = json!(range);
            let input = format!("{valid}\n{empty}\n{record}\n{valid}\n");
            let output = document_exchange("limit-record", input.as_bytes())?;
            if output.status.code() != Some(2)
                || output.stdout != plain.stdout.repeat(2)
                || utf8(&output.stderr) != "jlreq: line 3: invalid expected response\n"
            {
                return Err(io::Error::other(format!(
                    "expected rejection of {code} at {range:?}, got {output:?}"
                )));
            }
        }
    }
    Ok(())
}

#[test]
fn wire_document_checks_refusal_ranges_before_recomputing() {
    let request = json!({"writing_mode":"horizontal-tb","blocks":[],"line_extent":40});
    let mut record = document_message("refusal", "request", &request);
    record["rules"] = json!(["case"]);
    let answer = json!({"grid":null,"diagnostics":[],"spreads":[],"lines":[]});
    let response = document_message("refusal", "response", &answer);
    for (code, accepted, rejected) in [
        ("input.break-inside-construct", [1, 1], [1, 0]),
        ("compose.construct-limit", [0, 3], [1, 3]),
        ("compose.tab-stop-limit", [0, 0], [1, 1]),
        ("compose.transition-limit", [0, 207], [1, 207]),
        ("layout.heading-does-not-fit", [0, 3], [1, 3]),
        ("layout.footnote-does-not-fit", [1, 2], [1, 1]),
        ("layout.sidenote-does-not-fit", [0, 2], [2, 1]),
        ("layout.line-does-not-fit", [0, 1], [0, 0]),
        ("layout.illustration-does-not-fit", [0, 0], [0, 1]),
        ("layout.table-does-not-fit", [0, 0], [1, 1]),
        ("layout.label-does-not-fit", [0, 0], [1, 0]),
    ] {
        record["expected"] = json!({"refusal":{"block_id":"a","code":code,"range":accepted}});
        let valid = record.to_string();
        record["expected"]["refusal"]["range"] = json!(rejected);
        let input = format!("{valid}\n{record}\n{valid}\n");
        let output =
            document_exchange("recorded-refusal", input.as_bytes()).expect("recorded refusal");
        assert_eq!(output.status.code(), Some(2), "{code}");
        assert_eq!(utf8(&output.stdout), format!("{response}\n"), "{code}");
        assert_eq!(
            utf8(&output.stderr),
            "jlreq: line 2: invalid expected response\n",
            "{code}"
        );
    }
}

#[test]
fn wire_document_rejects_pages_and_unlabeled_rows_in_continuous_results() {
    let request = json!({"writing_mode":"horizontal-tb","blocks":[one_cell("a")],"line_extent":40});
    let mut record = checked_document_record("continuous", &request).expect("saved paragraph");
    let response = document_message("continuous", "response", &record["expected"]);
    let diagnostic = json!({"code":"c","jlreq":"J","severity":"info","range":null});
    record["expected"]["diagnostics"] = json!([{"block_id":"a","diagnostic":diagnostic}]);
    let valid = record.to_string();
    let line = record["expected"]["lines"][0]["line"].clone();
    for (key, invalid) in [
        ("spreads", json!([{}])),
        ("spreads", Value::Null),
        ("grid", json!({"width":40,"height":8,"line_extent":40})),
        ("lines", json!([{"line":line}])),
        ("lines", json!([{"block_id":"a","line":line,"page":1}])),
        ("diagnostics", json!([{"diagnostic":diagnostic}])),
        (
            "diagnostics",
            json!([{"block_id":"","diagnostic":diagnostic}]),
        ),
    ] {
        let mut malformed = record.clone();
        malformed["expected"][key] = invalid;
        let input = format!("{valid}\n{malformed}\n{valid}\n");
        let output =
            document_exchange("continuous-answer", input.as_bytes()).expect("saved result");
        assert_eq!(output.status.code(), Some(2), "{key}");
        assert_eq!(utf8(&output.stdout), format!("{response}\n"), "{key}");
        assert_eq!(
            utf8(&output.stderr),
            "jlreq: line 2: invalid expected response\n",
            "{key}"
        );
    }
}

#[test]
fn wire_document_checks_document_suite_data_before_recomputing() {
    let mut mixed = page_request("horizontal-tb", [8, 4, 6, 1], [4, 8]);
    mixed["blocks"] = json!([one_cell("a"), one_cell("b")]);
    let anchor = json!({"block_id":"a","offset":0});
    mixed["notes"] = json!([footnote("note", "a", 1)]);
    mixed["illustrations"] =
        json!([{"id":"plate","anchor":anchor,"size":{"inline":16,"block":20}}]);
    mixed["tables"] =
        json!([{"id":"table","anchor":anchor,"inline":32,"rows":[12,12,12],"header":[4]}]);

    let mut carry = page_request("horizontal-tb", [8, 4, 4, 2], [4, 8]);
    carry["blocks"] = mixed["blocks"].clone();
    carry["notes"] = json!([footnote("local", "b", 1), footnote("split", "a", 4)]);
    let continuous =
        json!({"writing_mode":"vertical-rl","line_extent":16,"blocks":[one_cell("p")]});
    let mut start = page_request("vertical-rl", [8, 4, 4, 2], [4, 8]);
    let mut heading = heading_block(2, false);
    heading["break_before"] = json!("verso");
    start["blocks"] = json!([heading, one_cell("p")]);
    let mut refused = mixed.clone();
    refused["tables"][0]["rows"] = json!([1000]);
    for request in [mixed, carry, continuous, start, refused] {
        let answer = document_body("recorded", &request).expect("computed answer");
        let mut record = document_message("recorded", "request", &request);
        record["rules"] = json!(["case"]);
        for expected in [
            &answer,
            &json!({"refusal":{"block_id":"x","code":"layout.heading-does-not-fit","range":[0,3]}}),
        ] {
            record["expected"] = expected.clone();
            let result = document_exchange("recorded-suite", record.to_string().as_bytes())
                .expect("checked record");
            assert_eq!(result.status.code(), Some(0), "{}", utf8(&result.stderr));
            assert_eq!(result.stderr, Vec::<u8>::new());
            let response = document_message("recorded", "response", &answer);
            assert_eq!(utf8(&result.stdout), format!("{response}\n"));
        }
    }
}

#[test]
fn wire_document_checks_document_suite_partitions_and_continuations() {
    let mut request = page_request("horizontal-tb", [8, 4, 4, 1], [4, 8]);
    request["blocks"] = json!([one_cell("a"), one_cell("b")]);
    request["notes"] = json!([footnote("local", "b", 1), footnote("split", "a", 4)]);
    let answer = document_body("carry-answer", &request).expect("continued note");
    let mut record = document_message("check", "request", &request);
    record["rules"] = json!(["a"]);
    for (path, value) in [
        ("/grid/height", json!(17)),
        ("/spreads/1/pages/0/side", json!("right")),
        ("/spreads/0/pages/0/columns/0/lines", json!([0, 3])),
        ("/lines/0/line/clusters/0/advance", json!(-1)),
        ("/lines/1/footnote/rule/length", json!(0)),
        ("/lines/3/footnote/next", Value::Null),
        ("/lines/5/footnote/previous", Value::Null),
        ("/lines/6/footnote/anchor/offset", json!(2)),
        ("/diagnostics", json!([{}])),
        (
            "",
            json!({"refusal":{"block_id":"p","code":"layout.table-does-not-fit","range":[0,1]}}),
        ),
    ] {
        let mut expected = answer.clone();
        *expected.pointer_mut(path).expect("fixture field") = value;
        record["expected"] = expected;
        check_record_failure(
            "bad-document-suite",
            &record.to_string(),
            "invalid expected response",
        )
        .expect(path);
    }
}

#[test]
fn wire_document_names_multiple_keys_in_each_fixed_frame() {
    let prefix = empty_request(b"ok");
    let before = document_exchange("keys-prefix", &prefix).expect("valid preceding paragraph");
    assert_eq!(before.status.code(), Some(0));
    for (frame, override_frame, source, end) in [
        ("full-em", None, "（\0", 4),
        ("half-em", None, "ab", 2),
        ("proportional", Some("full-em"), "日本語", 9),
    ] {
        let mut text = json!({"source":source,"size":{"inline":8,"block":8},"frame":frame,
            "clusters":[{"range":[0,end],"advance":8}]});
        if let Some(name) = override_frame {
            text["clusters"][0]["frame"] = json!(name);
        }
        let document = json!({"writing_mode":"horizontal-tb","line_extent":32,"blocks":[measured_block("p",&text)]});
        let mut envelope = parse_json(&utf8(&prefix)).expect("paragraph envelope");
        text["line_extent"] = json!(32);
        envelope["request"] = text;
        for request in [envelope, document_message("p", "request", &document)] {
            let input = [&prefix[..], format!("{request}\n").as_bytes(), &prefix].concat();
            let result = document_exchange("fixed-keys", &input).expect("invalid cluster");
            assert_eq!(result.status.code(), Some(2));
            assert_eq!(result.stdout, before.stdout);
            assert_eq!(
                utf8(&result.stderr),
                concat!(
                    "jlreq: input.cluster-covers-multiple-keys: ",
                    "a non-proportional shaped cluster may cover only one Appendix A key\n"
                )
            );
        }
    }
}

fn check_paragraph_failure(label: &str, request: &Value, reason: &str) -> io::Result<()> {
    let line = json!({
        "protocol": "jlreq.conformance.paragraph/1", "spec": "jlreq-2020-08-11+unicode-17.0.0",
        "id": "invalid", "request": request,
    });
    check_record_failure(label, &line.to_string(), reason)
}

#[test]
fn wire_document_checks_measured_fields_before_layout() -> io::Result<()> {
    for (fields, reason) in [
        (
            json!({"surplus":0,"source":false}),
            "unexpected request field",
        ),
        (
            json!({"source":false,"size":null}),
            "request source must be a string",
        ),
        (
            json!({"size":{"inline":0,"block":0,"extra":1}}),
            "invalid request size",
        ),
        (json!({"size":{},"frame":"unknown"}), "invalid size inline"),
        (
            json!({"size":{"inline":2_147_483_648_i64,"block":0}}),
            "invalid size inline",
        ),
        (
            json!({"size":{"inline":1,"block":-1},"frame":4}),
            "invalid size block",
        ),
        (
            json!({"frame":"unknown","clusters":null}),
            "invalid request frame",
        ),
        (
            json!({"clusters":{},"line_extent":0}),
            "invalid request clusters",
        ),
        (
            json!({"clusters":[{"range":[0,1],"advance":0}]}),
            "invalid request clusters",
        ),
        (
            json!({"clusters":[{"range":[0,3],"advance":-1}]}),
            "invalid request clusters",
        ),
        (
            json!({"clusters":[{"range":[0,3],"advance":8,"role":null}]}),
            "invalid request clusters",
        ),
        (json!({"clusters":[]}), "invalid request clusters"),
        (
            json!({"line_extent":0,"breaks":false}),
            "invalid line_extent",
        ),
        (
            json!({"line_extent":2_147_483_648_i64}),
            "invalid line_extent",
        ),
    ] {
        let mut request = json!({
            "source":"日", "size":{"inline":8,"block":8}, "frame":"full-em",
            "clusters":[{"range":[0,3],"advance":8}], "line_extent":8
        });
        for (name, value) in fields.as_object().expect("changed fields") {
            request[name] = value.clone();
        }
        check_paragraph_failure("bad-shape", &request, reason)?;
    }
    Ok(())
}

fn invalid_paragraph_settings() -> [(Value, &'static str); 23] {
    let breaks = "invalid breaks";
    let stops = "invalid tab_stops";
    let constructs = "invalid constructs";
    [
        (
            json!({"tab_stops":[{"position":0,"alignment":"start"}],"alignment":42}),
            stops,
        ),
        (json!({"breaks":null,"constructs":0}), breaks),
        (json!({"breaks":[{"kind":"allowed","offset":0}]}), breaks),
        (json!({"breaks":[{"kind":"mandatory","offset":2}]}), breaks),
        (json!({"breaks":[{"kind":"mandatory","offset":4}]}), breaks),
        (json!({"breaks":[{"kind":"invalid","offset":1}]}), breaks),
        (
            json!({"constructs":[{"kind":"formula","range":[1,3]}],"tab_stops":null}),
            constructs,
        ),
        (
            json!({"constructs":[{"kind":"unknown","range":[0,1]}]}),
            constructs,
        ),
        (
            json!({"constructs":[{"kind":"jidori","range":[1,4],"cells":65_536}]}),
            constructs,
        ),
        (
            json!({"constructs":[{"kind":"emphasis-dots","range":[1,4],"mark":".."}]}),
            constructs,
        ),
        (
            json!({"constructs":[{"kind":"script","range":[1,4],"annotation":{}}]}),
            constructs,
        ),
        (
            json!({"tab_stops":[{"position":8,"alignment":"character"}]}),
            stops,
        ),
        (
            json!({"tab_stops":[{"position":8,"alignment":"start","character":"."}]}),
            stops,
        ),
        (
            json!({"first_line_indent":16,"alignment":"?"}),
            "invalid first_line_indent",
        ),
        (json!({"first_line_indent":-1}), "invalid first_line_indent"),
        (
            json!({"alignment":"?","widow_minimum_clusters":false}),
            "invalid alignment",
        ),
        (
            json!({"widow_minimum_clusters":65_536,"writing_mode":false}),
            "invalid widow_minimum_clusters",
        ),
        (
            json!({"writing_mode":false,"style":0}),
            "writing_mode must be a string",
        ),
        (json!({"writing_mode":"right"}), "invalid writing_mode"),
        (json!({"style":0}), "invalid style"),
        (json!({"style":{"unknown":"none"}}), "invalid style"),
        (json!({"style":"missing"}), "invalid style"),
        (
            json!({"breaks":[{"offset":1,"kind":"allowed"},{"offset":1,"kind":"mandatory"}],
                 "alignment":false}),
            "invalid alignment",
        ),
    ]
}

fn annotated_paragraph(kind: &str, annotation: &Value) -> Value {
    json!({
        "source":"月", "size":{"inline":8,"block":8}, "frame":"full-em",
        "clusters":[{"range":[0,3],"advance":8}],
        "constructs":[{"kind":kind,"range":[0,3],"annotation":annotation}]
    })
}

fn paragraph_inputs(text: &Value) -> io::Result<[Value; 2]> {
    let mut envelope = parse_json(&utf8(&empty_request(b"ok")))?;
    let mut paragraph = text.clone();
    paragraph
        .as_object_mut()
        .ok_or_else(|| io::Error::other("missing text object"))?
        .insert("line_extent".into(), json!(32));
    envelope
        .as_object_mut()
        .ok_or_else(|| io::Error::other("missing envelope"))?
        .insert("request".into(), paragraph);
    let document = json!({"writing_mode":"horizontal-tb","line_extent":32,"blocks":[measured_block("p",text)]});
    Ok([envelope, document_message("p", "request", &document)])
}

fn measured_stops(count: usize) -> Value {
    Value::Array(
        (1..=count)
            .map(|position| json!({"alignment":"start","position":position}))
            .collect(),
    )
}

fn measured_formulas(count: usize, end: usize) -> Value {
    Value::Array(vec![json!({"kind":"formula","range":[0,end]}); count])
}

fn paragraph_response(label: &str, [envelope, document]: [Value; 2]) -> io::Result<Value> {
    let input = format!("{envelope}\n{document}\n");
    let output = document_exchange(label, input.as_bytes())?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(io::Error::other(format!("{label} failed: {output:?}")));
    }
    let source = utf8(&output.stdout);
    let mut rows = source.lines();
    let mut read = || {
        let row = rows
            .next()
            .ok_or_else(|| io::Error::other("missing reply"))?;
        parse_json(row)?
            .get("response")
            .cloned()
            .ok_or_else(|| io::Error::other("missing response"))
    };
    let paragraph = read()?;
    if read()? != migrated_response(&paragraph) || rows.next().is_some() {
        return Err(io::Error::other(format!("migration mismatch: {source}")));
    }
    Ok(paragraph)
}

#[test]
fn wire_document_places_nested_warichu_once() {
    let outer = json!({"kind":"warichu","range":[0,12]});
    for mode in ["horizontal-tb", "vertical-rl"] {
        for breaks in [json!([]), json!([{"offset":6,"kind":"mandatory"}])] {
            let place = |constructs: Value| {
                let mut text = wrap_paragraph(4)["text"].take();
                text["alignment"] = json!("start");
                text["breaks"] = breaks.clone();
                text["constructs"] = constructs;
                let mut inputs = paragraph_inputs(&text).expect("measured notes");
                for message in &mut inputs {
                    message["request"]["writing_mode"] = json!(mode);
                }
                paragraph_response("nested-warichu", inputs).expect("stacked layout")
            };
            let expected = place(json!([outer]));
            let first = &expected["lines"][0];
            let divided = breaks != json!([]);
            assert_eq!(first["range"], json!([0, if divided { 6 } else { 12 }]));
            assert_eq!(first["inline_extent"], if divided { 8 } else { 16 });
            for range in [[0, 6], [3, 9], [6, 12], [0, 12]] {
                let inner = json!({"kind":"warichu","range":range});
                assert_eq!(place(json!([inner, outer])), expected);
                assert_eq!(place(json!([outer, inner])), expected);
            }
        }
    }
}

#[test]
fn wire_document_prices_each_warichu_declaration() {
    let mut text = wrap_paragraph(5)["text"].take();
    text["alignment"] = json!("start");
    for (ordinal, advance) in [8, 20, 8, 28, 8].into_iter().enumerate() {
        text["clusters"][ordinal]["advance"] = json!(advance);
    }
    let note = json!({"kind":"warichu","range":[0,15]});
    for (count, split) in [(1, 12), (2, 9)] {
        text["constructs"] = Value::Array(vec![note.clone(); count]);
        let mut inputs = paragraph_inputs(&text).expect("priced notes");
        for message in &mut inputs {
            message["request"]["line_extent"] = json!(24);
        }
        let response = paragraph_response("warichu-price", inputs).expect("three lines");
        let lines = &response["lines"];
        assert_eq!(lines[0]["range"], json!([0, 6]));
        assert_eq!(lines[1]["range"], json!([6, split]));
        assert_eq!(lines[2]["range"], json!([split, 15]));
    }
}

#[test]
fn wire_document_projects_only_math_tokens_inside_declared_formulas() {
    for (source, frame, role, em, token) in [
        ("=", "full-em", "text", 8, true),
        ("＋", "half-em", "formula", 11, true),
        ("−", "proportional", "formula", 9, true),
        ("a", "full-em", "text", 8, false),
        ("=\u{0338}", "proportional", "text", 8, false),
    ] {
        let end = source.len();
        let formula = json!({"kind":"formula","range":[0,end]});
        let mark = json!({"kind":"emphasis-dots","range":[0,end],"mark":"•"});
        for (declared, constructs) in [
            (false, json!([])),
            (false, json!([mark])),
            (true, json!([formula])),
            (true, json!([mark, formula])),
            (true, json!([formula, mark])),
        ] {
            let text = json!({
                "source":source,"frame":frame,"size":{"inline":8,"block":8},
                "clusters":[{"range":[0,end],"advance":17,"role":role,"size":{"inline":em,"block":8}}],
                "alignment":"start","constructs":constructs
            });
            let inputs = paragraph_inputs(&text).expect("measured cluster");
            let reply = paragraph_response("math-body", inputs).expect("one sign");
            let line = &reply["lines"][0];
            let expected = if declared && token { em } else { 17 };
            assert_eq!(line["inline_extent"], expected, "{text}");
            assert_eq!(line["clusters"][0]["advance"], expected, "{text}");
        }
    }
}

#[test]
fn wire_document_keeps_formula_spacing_inside_warichu() {
    let note = json!({"kind":"warichu","range":[0,3]});
    for (start, step) in [(0, 10), (1, 8)] {
        let formula = json!({"kind":"formula","range":[start,3]});
        for constructs in [json!([note, formula]), json!([formula, note])] {
            let text = json!({
                "source":"x=+", "size":{"inline":8,"block":8}, "frame":"proportional",
                "clusters":[
                    {"range":[0,1],"advance":8},
                    {"range":[1,2],"advance":8},
                    {"range":[2,3],"advance":8}
                ],
                "constructs":constructs,"alignment":"start",
                "breaks":[{"offset":2,"kind":"allowed"}]
            });
            let inputs = paragraph_inputs(&text).expect("warichu and formula");
            let answer = paragraph_response("warichu-formula", inputs).expect("both layouts");
            let line = &answer["lines"][0];
            assert_eq!(line["range"], json!([0, 3]));
            assert_eq!(line["inline_extent"], step + 8);
            let members = &line["clusters"];
            assert_eq!(members[0]["advance"], step);
            assert_eq!(members[1]["inline"], step);
            assert_eq!(members[1]["block"], -4);
            assert_eq!(members[2]["inline"], 0);
            assert_eq!(members[2]["block"], 4);
        }
    }
}

/// Extending the symbol by one unit makes the operator break preferable despite its charge.
#[test]
fn wire_document_charges_each_display_formula_break_once() {
    for (width, first_end) in [(80, 1), (81, 2)] {
        for declarations in [1, 2] {
            let text = json!({
                "source":"a=+", "size":{"inline":8,"block":8}, "frame":"full-em",
                "clusters":[
                    {"range":[0,1],"advance":8},
                    {"range":[1,2],"advance":width,"size":{"inline":width,"block":8}},
                    {"range":[2,3],"advance":8}
                ],
                "constructs":measured_formulas(declarations,3), "alignment":"start",
                "breaks":[{"offset":1,"kind":"allowed"},{"offset":2,"kind":"allowed"}]
            });
            let [mut envelope, mut document] = paragraph_inputs(&text).expect("formula inputs");
            for message in [&mut envelope, &mut document] {
                message["request"]["line_extent"] = json!(8 + width);
            }
            let reply =
                paragraph_response("display-charge", [envelope, document]).expect("formula");
            assert_eq!(reply["lines"][0]["range"], json!([0, first_end]));
            assert_eq!(reply["lines"][1]["range"], json!([first_end, 3]));
        }
    }
}

#[test]
fn wire_document_applies_table_two_at_formula_endpoints() {
    let left = json!({"kind":"formula","range":[0,3]});
    let right = json!({"kind":"formula","range":[3,6]});
    for declarations in [json!([left]), json!([right]), json!([left, right])] {
        let mut block = wrap_paragraph(2);
        block["text"]["constructs"] = declarations;
        let request = json!({"writing_mode":"horizontal-tb","line_extent":8,"blocks":[block]});
        let layout = document_body("formula-edge", &request).expect("two ideographs");
        assert_eq!(layout["lines"][0]["line"]["range"], json!([0, 3]));
        assert_eq!(layout["lines"][1]["line"]["range"], json!([3, 6]));
        assert_eq!(layout["diagnostics"], json!([]));
    }
}

#[test]
fn wire_document_applies_common_prohibitions_before_math_token_breaks() {
    for (source, offset, formula, permitted) in [
        ("日=", 3, false, true),
        ("＋日", 3, false, true),
        ("=日", 1, true, true),
        ("日+", 3, true, true),
        ("「=", 3, true, false),
        ("=」", 1, true, false),
        ("＋。", 3, true, false),
    ] {
        let end = source.len();
        let mut text = json!({
            "source":source,"size":{"inline":8,"block":8},"frame":"full-em",
            "clusters":[{"range":[0,offset],"advance":8},{"range":[offset,end],"advance":8}],
            "breaks":[{"offset":offset,"kind":"allowed"}],"alignment":"start"
        });
        if formula {
            text["constructs"] = measured_formulas(1, end);
        }
        let request = json!({
            "writing_mode":"horizontal-tb","line_extent":8,"blocks":[measured_block("p",&text)]
        });
        let layout = document_body("math-cut", &request).expect("two measured clusters");
        let first_end = if permitted { offset } else { end };
        assert_eq!(
            layout["lines"][0]["line"]["range"],
            json!([0, first_end]),
            "{source}"
        );
        if permitted {
            assert_eq!(
                layout["lines"][1]["line"]["range"],
                json!([offset, end]),
                "{source}"
            );
        }
    }
}

#[test]
fn wire_document_spaces_display_math_symbols_only_beside_an_operand() {
    for (source, frame, advance) in [
        ("日=", "full-em", 8),
        ("=日", "full-em", 8),
        ("「=", "full-em", 4),
        ("=」", "full-em", 8),
        ("=。", "full-em", 8),
        ("x=", "full-em", 8),
        ("x=", "proportional", 10),
        ("＝x", "proportional", 10),
        ("x+", "proportional", 8),
        ("=+", "proportional", 8),
    ] {
        let (offset, _) = source.char_indices().nth(1).expect("two characters");
        let end = source.len();
        let text = json!({
            "source":source,"size":{"inline":8,"block":8},"frame":frame,
            "clusters":[{"range":[0,offset],"advance":8},{"range":[offset,end],"advance":8}],
            "constructs":measured_formulas(1,end),"alignment":"start"
        });
        let request = json!({
            "writing_mode":"horizontal-tb","line_extent":40,"blocks":[measured_block("p",&text)]
        });
        let layout = document_body("math-gap", &request).expect("one formula");
        let line = &layout["lines"][0]["line"];
        assert_eq!(
            line["clusters"][0]["advance"],
            json!(advance),
            "{source} {frame}"
        );
        assert_eq!(
            line["clusters"][1]["inline"],
            json!(advance),
            "{source} {frame}"
        );
    }
}

fn search_budget_inputs(
    count: usize,
    formulas: usize,
    omitted: [usize; 2],
) -> io::Result<[Value; 2]> {
    let mut block = wrap_paragraph(count);
    let text = block
        .get_mut("text")
        .ok_or_else(|| io::Error::other("missing paragraph"))?;
    text["constructs"] = measured_formulas(formulas, 3);
    text["breaks"]
        .as_array_mut()
        .ok_or_else(|| io::Error::other("missing break positions"))?
        .retain(|item| !omitted.iter().any(|&at| item["offset"] == at));
    paragraph_inputs(text)
}

/// With 67 possible ends, the 2,278 pairs cost 3,488 units each plus the span in clusters.
/// The omitted breaks add 1,942 or 1,943 clusters to the base sum of 52,394.
#[test]
fn wire_document_refuses_only_work_above_the_paragraph_budget_and_continues() {
    let [at, document] = search_budget_inputs(69, 3487, [45, 96]).expect("8,000,000 units");
    let [over, flow] = search_budget_inputs(69, 3487, [57, 69]).expect("8,000,001 units");
    let following = empty_request(b"after");
    let input = format!("{at}\n{over}\n{flow}\n{document}\n{}", utf8(&following));
    let output = document_exchange("search-budget", input.as_bytes())
        .expect("paragraphs at and over the limit");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(output.stderr, Vec::<u8>::new());
    let source = utf8(&output.stdout);
    let mut rows = source.lines();
    let mut read = || parse_json(rows.next().expect("one reply per request")).expect("response");
    let first = read();
    assert_eq!(first["response"]["lines"][0]["range"][0], 0);
    let refusal = json!({"refusal":{"code":"compose.transition-limit","range":[0,207]}});
    assert_eq!(read()["response"], refusal);
    assert_eq!(
        read(),
        document_message("p", "response", &migrated_response(&refusal))
    );
    assert_eq!(read()["response"], migrated_response(&first["response"]));
    assert_eq!(read()["id"], "after");
    assert!(rows.next().is_none());
    assert!(source.ends_with('\n'));
    let mut check = conformance();
    check.arg("validate");
    let validated =
        output_with_stdin(check, "search-budget", &output.stdout).expect("validate replies");
    assert!(validated.status.success(), "{}", utf8(&validated.stderr));
}

/// No minimum width exceeds the line extent, so every raw start is inspected.
/// The 4,000 admitted ends require 8,002,000 inspections and exhaust the paragraph budget.
#[test]
#[ignore = "the dense search runs in release mode with the document engines"]
fn wire_document_refuses_a_fitting_paragraph_after_eight_million_inspections() {
    let block = wrap_paragraph(4000);
    let [_, mut document] = paragraph_inputs(&block["text"]).expect("dense paragraph");
    document["request"]["line_extent"] = json!(32000);
    let following = empty_request(b"after");
    let input = format!("{document}\n{}", utf8(&following));
    let output = document_exchange("dense-search", input.as_bytes()).expect("paragraph search");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(output.stderr, Vec::<u8>::new());
    let source = utf8(&output.stdout);
    let mut replies = source.lines().map(|s| parse_json(s).expect("response"));
    let refusal =
        json!({"refusal":{"block_id":"p","code":"compose.transition-limit","range":[0,12000]}});
    assert_eq!(
        replies.next(),
        Some(document_message("p", "response", &refusal))
    );
    assert_eq!(replies.next().expect("following request")["id"], "after");
    assert!(replies.next().is_none());
    assert!(source.ends_with('\n'));
}

/// The first search costs 4,000,000 or 4,000,001 units.
#[test]
fn wire_document_charges_the_widow_retry_to_the_same_paragraph() {
    let [_, mut at] = search_budget_inputs(55, 2775, [51, 63]).expect("two full passes");
    let [_, mut over] = search_budget_inputs(55, 2775, [45, 78]).expect("two excess units");
    let once = over.clone();
    for input in [&mut at, &mut over] {
        input["request"]["blocks"][0]["text"]["widow_minimum_clusters"] = json!(8);
    }
    let input = format!("{at}\n{over}\n{once}\n");
    let output = document_exchange("widow-budget", input.as_bytes()).expect("widow search");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(output.stderr, Vec::<u8>::new());
    let source = utf8(&output.stdout);
    let mut replies = source
        .lines()
        .map(|s| parse_json(s).expect("paragraph reply"));
    let first = replies.next().expect("inclusive limit");
    assert_eq!(
        first["response"]["diagnostics"][0]["diagnostic"]["code"],
        "layout.widow"
    );
    let refusal =
        json!({"refusal":{"block_id":"p","code":"compose.transition-limit","range":[0,165]}});
    assert_eq!(
        replies.next(),
        Some(document_message("p", "response", &refusal))
    );
    let last = replies.next().expect("single pass");
    assert_eq!(last["response"]["lines"][0]["block_id"], "p");
    assert_eq!(last["response"]["diagnostics"], json!([]));
    assert!(replies.next().is_none());
}

fn check_paragraph_limit(text: &Value, code: &str, end: usize) -> io::Result<()> {
    let [mut single, _] = paragraph_inputs(text)?;
    *single
        .pointer_mut("/request/line_extent")
        .ok_or_else(|| io::Error::other("missing line measure"))? = json!(8200);
    let blocks = json!([one_cell("before"), measured_block("p", text)]);
    let body = json!({"writing_mode":"horizontal-tb","line_extent":8192,"blocks":blocks});
    let flow = document_message("p", "request", &body);
    let mut page = page_request("horizontal-tb", [8, 1024, 4, 1], [4, 0]);
    *page
        .get_mut("blocks")
        .ok_or_else(|| io::Error::other("missing page blocks"))? = blocks;
    let paginated = document_message("page", "request", &page);
    let rest = json!({"writing_mode":"horizontal-tb","blocks":[],"line_extent":32});
    let following = document_message("after", "request", &rest);
    let input = format!("{single}\n{flow}\n{paginated}\n{following}\n");
    let output = document_exchange("paragraph-limit", input.as_bytes())?;
    let first = json!({
        "protocol":"jlreq.conformance.paragraph/1","spec":single.get("spec"),"id":"ok",
        "response":{"refusal":{"code":code,"range":[0,end]}}
    });
    let refused = json!({"refusal":{"code":code,"range":[0,end],"block_id":"p"}});
    let continuous = document_message("p", "response", &refused);
    let paged = document_message("page", "response", &refused);
    let empty = json!({"grid":null,"diagnostics":[],"spreads":[],"lines":[]});
    let after = document_message("after", "response", &empty);
    if output.status.code() != Some(0)
        || !output.stderr.is_empty()
        || utf8(&output.stdout) != format!("{first}\n{continuous}\n{paged}\n{after}\n")
    {
        return Err(io::Error::other(format!("expected {code}, got {output:?}")));
    }
    let mut check = conformance();
    check.arg("validate");
    let validated = output_with_stdin(check, "paragraph-limit", &output.stdout)?;
    if !validated.status.success() {
        return Err(io::Error::other(utf8(&validated.stderr).into_owned()));
    }
    Ok(())
}

#[test]
fn wire_document_accepts_the_last_construct_and_tab_stop() {
    let mut request =
        json!({"writing_mode":"horizontal-tb","blocks":[one_cell("p")],"line_extent":8192});
    let expected = document_body("before-limits", &request).expect("one character");
    assert_eq!(expected["lines"][0]["line"]["range"], json!([0, 3]));
    request["blocks"][0]["text"]["constructs"] = measured_formulas(4096, 3);
    request["blocks"][0]["text"]["tab_stops"] = measured_stops(4096);
    assert_eq!(
        document_body("at-limits", &request).expect("inclusive limits"),
        expected
    );
}

#[test]
fn wire_document_refuses_excess_tab_stops_even_in_an_empty_paragraph() {
    let mut block = one_cell("p");
    block["text"]["tab_stops"] = measured_stops(4097);
    check_paragraph_limit(&block["text"], "compose.tab-stop-limit", 3).expect("paragraph refusal");
    block["text"]["source"] = json!("");
    block["text"]["clusters"] = json!([]);
    check_paragraph_limit(&block["text"], "compose.tab-stop-limit", 0).expect("paragraph refusal");
}

#[test]
fn wire_document_refuses_excess_constructs_before_excess_tab_stops() {
    let mut block = one_cell("p");
    block["text"]["constructs"] = measured_formulas(4097, 3);
    check_paragraph_limit(&block["text"], "compose.construct-limit", 3).expect("paragraph refusal");
    block["text"]["tab_stops"] = measured_stops(4097);
    check_paragraph_limit(&block["text"], "compose.construct-limit", 3).expect("paragraph refusal");
}

#[test]
fn wire_document_checks_note_limits_after_body_and_illustration_refusals() {
    let mut request = page_request("horizontal-tb", [8, 1024, 4, 1], [4, 0]);
    request["blocks"] = json!([one_cell("p")]);
    request["notes"] = json!([footnote("n", "p", 1)]);
    request["notes"][0]["text"]["tab_stops"] = measured_stops(4097);
    assert_eq!(
        document_body("note-limit", &request).expect("oversize note"),
        json!({"refusal":{"code":"compose.tab-stop-limit","block_id":"n","range":[0,3]}})
    );
    let mut block = wrap_paragraph(2);
    block["text"]["constructs"] = measured_formulas(4097, 6);
    block["text"]["breaks"] = json!([]);
    request["blocks"] = json!([block]);
    assert_eq!(
        document_body("body-limit", &request).expect("body priority"),
        json!({"refusal":{"code":"compose.construct-limit","block_id":"p","range":[0,6]}})
    );
    request["blocks"][0]["text"]["breaks"] = json!([{"offset":3,"kind":"mandatory"}]);
    assert_eq!(
        document_body("refused-break", &request).expect("refused break"),
        json!({"refusal":{"code":"input.break-inside-construct","block_id":"p","range":[3,3]}})
    );
    request["illustrations"] = json!([{"id":"fig","anchor":{"block_id":"p","offset":0},
                                       "size":{"inline":8193,"block":8}}]);
    assert_eq!(
        document_body("figure-first", &request).expect("illustration priority"),
        json!({"refusal":{"code":"layout.illustration-does-not-fit","block_id":"fig","range":[0,0]}})
    );
    request["notes"][0]["anchor"]["block_id"] = json!("absent");
    let invalid = document_message("bad", "request", &request);
    check_diagnostic(
        "invalid-mark",
        &invalid.to_string(),
        "a footnote must reference the start of a body cluster",
    )
    .expect("invalid reference before refusal");
}

fn measured_pair() -> Value {
    json!({
        "source":"\u{02e5}\u{02e9}", "size":{"inline":8,"block":8}, "frame":"proportional",
        "clusters":[{"range":[0,2],"advance":8},{"range":[2,4],"advance":8}]
    })
}

fn ruby_text() -> Value {
    json!({"source":"ab","size":{"inline":8,"block":8},"frame":"full-em",
        "clusters":[{"range":[0,1],"advance":8},{"range":[1,2],"advance":8}]})
}

fn ruby_ligature() -> Value {
    json!({"source":"ab","size":{"inline":8,"block":8},"frame":"proportional",
        "clusters":[{"range":[0,2],"advance":16}]})
}

fn run_pair(base: [u32; 2], annotation: [u32; 2]) -> Value {
    json!({"base":base,"annotation":annotation})
}

fn inline_ruby(kind: &str, mark: &Value, runs: &Value) -> Value {
    json!({"kind":"ruby","range":[0,2],"ruby_kind":kind,"annotation":mark,"runs":runs})
}

#[test]
fn wire_document_diagnoses_ruby_counts_partitions_and_completion() -> io::Result<()> {
    let mark = ruby_text();
    let empty = json!({"source":"","size":{"inline":4,"block":4},"frame":"full-em","clusters":[]});
    let first = run_pair([0, 1], [0, 1]);
    let second = run_pair([1, 2], [1, 2]);
    let count = "ruby-without-runs: ruby must contain at least one base-to-annotation run";
    let base =
        "invalid-ruby-base-run: ruby base runs must partition the declared base in source order";
    let reading =
        "invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation";
    let incomplete =
        "incomplete-ruby-runs: ruby runs must cover both base and annotation completely";
    let one = "group-ruby-run-count: group ruby has exactly one run";
    for (annotation, kind, runs, reason) in [
        (&empty, "group", json!([]), count),
        (&mark, "mono", json!([]), count),
        (&mark, "group", json!([first, second]), one),
        (&mark, "group", json!([second, first]), one),
        (&mark, "jukugo", json!([second]), base),
        (&mark, "mono", json!([first, first]), base),
        (&mark, "mono", json!([run_pair([0, 1], [1, 2])]), reading),
        (&mark, "jukugo", json!([first]), incomplete),
        (
            &mark,
            "group",
            json!([run_pair([0, 2], [0, 1])]),
            incomplete,
        ),
        (
            &mark,
            "group",
            json!([run_pair([0, 1], [0, 2])]),
            incomplete,
        ),
    ] {
        let mut text = ruby_text();
        text["constructs"] = json!([inline_ruby(kind, annotation, &runs)]);
        check_input_error(&text, reason)?;
    }
    Ok(())
}

#[test]
fn wire_document_checks_ruby_associations_before_base_cluster_boundaries() -> io::Result<()> {
    let mut text = ruby_ligature();
    let first = run_pair([0, 1], [0, 1]);
    let second = run_pair([1, 2], [1, 2]);
    let bad = run_pair([1, 2], [0, 2]);
    let missing = "ruby-without-runs: ruby must contain at least one base-to-annotation run";
    let reading =
        "invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation";
    let no_runs = inline_ruby("group", &ruby_text(), &json!([]));
    text["constructs"] = json!([{"kind":"warichu","range":[0,1]},no_runs]);
    check_input_error(&text, missing)?;
    text["constructs"] = json!([no_runs]);
    text["constructs"][0]["range"] = json!([0, 1]);
    check_input_error(&text, missing)?;
    text["constructs"] = json!([inline_ruby("mono", &ruby_text(), &json!([first, bad]))]);
    check_input_error(&text, reading)?;
    text["constructs"] = json!([inline_ruby(
        "jukugo",
        &ruby_ligature(),
        &json!([first, second])
    )]);
    check_input_error(&text, reading)?;
    let paired = json!([run_pair([0, 1], [0, 2]), run_pair([1, 2], [2, 4])]);
    text["constructs"] = json!([inline_ruby("jukugo", &measured_pair(), &paired)]);
    check_input_error(&text, reading)?;
    Ok(())
}

#[test]
fn wire_document_checks_ruby_bases_against_whole_clusters_and_keys() -> io::Result<()> {
    let split = "ruby-run-splits-cluster: ruby base runs must end at shaped-cluster boundaries";
    let mark = ruby_text();
    let mut text = ruby_text();
    let full = json!([run_pair([0, 2], [0, 2])]);
    text["constructs"] = json!([inline_ruby("mono", &mark, &full)]);
    check_input_error(
        &text,
        "mono-ruby-run-shape: each mono-ruby run must cover exactly one shaped base cluster",
    )?;
    let halves = json!([run_pair([0, 1], [0, 1]), run_pair([1, 2], [1, 2])]);
    let mut grouped = ruby_ligature();
    grouped["constructs"] = json!([inline_ruby("mono", &mark, &halves)]);
    check_input_error(&grouped, split)?;
    let mut pair = measured_pair();
    let runs = json!([run_pair([0, 2], [0, 1]), run_pair([2, 4], [1, 2])]);
    pair["constructs"] = json!([inline_ruby("jukugo", &mark, &runs)]);
    pair["constructs"][0]["range"] = json!([0, 4]);
    check_input_error(&pair, split)?;
    Ok(())
}

#[test]
fn wire_document_keeps_separate_measurements_of_an_appendix_pair() {
    let pair = measured_pair();
    let mut ruby = pair.clone();
    ruby["constructs"] = json!([{"kind":"ruby","range":[0,4],"ruby_kind":"group","annotation":pair,
        "runs":[{"base":[0,4],"annotation":[0,4]}]}]);
    for text in [pair, ruby] {
        for (index, request) in paragraph_inputs(&text)
            .expect("valid envelopes")
            .iter()
            .enumerate()
        {
            let output = document_exchange("complete-pair", format!("{request}\n").as_bytes())
                .expect("pair responses");
            assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
            assert_eq!(output.stderr, Vec::<u8>::new());
            let answer = parse_json(&utf8(&output.stdout)).expect("one response");
            let row = &answer["response"]["lines"][0];
            let line = if index == 0 { row } else { &row["line"] };
            assert_eq!(line["range"], json!([0, 4]));
            assert_eq!(line["clusters"][0]["range"], json!([0, 2]));
            assert_eq!(line["clusters"][1]["range"], json!([2, 4]));
        }
    }
}

#[test]
fn wire_document_restarts_tab_stops_at_mandatory_breaks_inside_groups() -> io::Result<()> {
    let mut text = json!({
        "source":"\tab\tc","frame":"proportional","size":{"inline":8,"block":8},
        "clusters":[{"range":[0,1],"advance":8},{"range":[1,2],"advance":8},
                    {"range":[2,3],"advance":8},{"range":[3,4],"advance":8},
                    {"range":[4,5],"advance":8}],
        "constructs":[{"kind":"furiwake","range":[1,3],"columns":2,"line_gap":0}],
        "breaks":[{"kind":"allowed","offset":2}],
        "tab_stops":[{"position":16,"alignment":"start"}]
    });
    check_input_error(
        &text,
        "insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line",
    )?;
    text["breaks"][0]["kind"] = json!("mandatory");
    let accepted = paragraph_inputs(&text)?;
    text["constructs"] = json!([{"kind":"tate-chu-yoko","range":[1,3]}]);
    for (mut refused, success) in paragraph_inputs(&text)?.into_iter().zip(accepted) {
        refused["request"]["writing_mode"] = json!("vertical-rl");
        let input = format!("{refused}\n{success}\n");
        let output = document_exchange("grouped-tab-stop", input.as_bytes())?;
        if output.status.code() != Some(0) || !output.stderr.is_empty() {
            return Err(io::Error::other(format!(
                "expected clean exit, got {output:?}"
            )));
        }
        let responses = utf8(&output.stdout)
            .lines()
            .map(parse_json)
            .collect::<Result<Vec<_>, _>>()?;
        let [first, second] = responses.as_slice() else {
            return Err(io::Error::other("expected a refusal and a layout"));
        };
        let refusal = &first["response"]["refusal"];
        if refusal["code"] != "input.break-inside-construct"
            || refusal["range"] != json!([2, 2])
            || second["response"]["lines"].as_array().map(Vec::len) != Some(2)
        {
            return Err(io::Error::other(format!(
                "unexpected responses {responses:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn wire_document_counts_both_measured_clusters_before_checking_furiwake_splits() -> io::Result<()> {
    let mut text = measured_pair();
    text["constructs"] = json!([{"kind":"furiwake","range":[0,4],"columns":2,"line_gap":0}]);
    check_input_error(
        &text,
        "furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines",
    )?;
    text["constructs"][0]["columns"] = json!(3);
    check_input_error(
        &text,
        "furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster",
    )
}

#[test]
fn wire_document_blocks_breaks_and_constructs_inside_an_appendix_pair() -> io::Result<()> {
    let mut text = measured_pair();
    text["breaks"] = json!([{"kind":"allowed","offset":2}]);
    check_input_error(
        &text,
        "break-splits-cluster: break offsets must be shaped-cluster boundaries",
    )?;
    text["constructs"] = json!([{"kind":"warichu","range":[2,4]}]);
    check_input_error(
        &text,
        "construct-splits-cluster: construct endpoints must be shaped-cluster boundaries",
    )?;
    Ok(())
}

#[test]
fn wire_document_accepts_empty_mark_and_script_annotations() {
    let mark = json!({"source":"","size":{"inline":4,"block":4},"frame":"full-em","clusters":[]});
    for kind in ["reference-mark", "script"] {
        let text = annotated_paragraph(kind, &mark);
        for (index, request) in paragraph_inputs(&text)
            .expect("valid envelopes")
            .iter()
            .enumerate()
        {
            let output = document_exchange("empty-annotation", format!("{request}\n").as_bytes())
                .expect("matching responses");
            assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
            assert_eq!(output.stderr, Vec::<u8>::new());
            let answer = parse_json(&utf8(&output.stdout)).expect("one line of output");
            let row = &answer["response"]["lines"][0];
            let line = if index == 0 { row } else { &row["line"] };
            assert_eq!(line["range"], json!([0, 3]));
            assert_eq!(line["attachments"], json!([]));
            assert_eq!(line["clusters"][0]["advance"], 8);
        }
    }
}

#[test]
fn wire_document_checks_annotation_measurements_before_key_membership() -> io::Result<()> {
    let mark = json!({"source":"ab","size":{"inline":4,"block":4},"frame":"full-em",
        "clusters":[{"range":[0,2],"advance":4}]});
    let mut incomplete = mark.clone();
    incomplete["clusters"][0]["range"] = json!([0, 1]);
    for kind in ["reference-mark", "script", "ruby"] {
        let annotated = |annotation: &Value| {
            let mut text = annotated_paragraph(kind, annotation);
            if kind == "ruby" {
                text["constructs"][0]["ruby_kind"] = json!("group");
                text["constructs"][0]["runs"] = json!([{"base":[0,3],"annotation":[0,2]}]);
            }
            text
        };
        for (value, reason) in [
            (&incomplete, "invalid constructs"),
            (&mark, "invalid alignment"),
        ] {
            let mut text = annotated(value);
            text["alignment"] = Value::Null;
            for request in paragraph_inputs(&text)? {
                check_record_failure("annotation-fields", &request.to_string(), reason)?;
            }
        }
        check_input_error(
            &annotated(&mark),
            "cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key",
        )?;
    }
    Ok(())
}

#[test]
fn wire_document_checks_both_ruby_run_ranges_before_later_settings() -> io::Result<()> {
    let annotation = json!({
        "source":"𠮟", "size":{"inline":4,"block":4}, "frame":"full-em",
        "clusters":[{"range":[0,4],"advance":4}]
    });
    let invalid = "invalid constructs";
    let later = "invalid alignment";
    for (base, reading, reason) in [
        ([0, 4], [0, 4], invalid),
        ([1, 5], [0, 4], invalid),
        ([1, 2], [0, 4], invalid),
        ([2, 4], [0, 4], invalid),
        ([4, 4], [0, 4], invalid),
        ([1, 4], [0, 5], invalid),
        ([1, 4], [0, 3], invalid),
        ([1, 4], [1, 4], invalid),
        ([1, 4], [0, 0], invalid),
        ([1, i64::MAX], [0, 4], invalid),
        ([1, 4], [0, 2_147_483_648_i64], invalid),
        ([1, 4], [0, 4], later),
    ] {
        let ruby = json!({"kind":"ruby","range":[1,4],"ruby_kind":"group","annotation":annotation,
            "runs":[{"base":base,"annotation":reading}]});
        let mut text = json!({"source":"a月z","size":{"inline":8,"block":8},"frame":"full-em",
            "clusters":[{"range":[0,1],"advance":8},{"range":[1,4],"advance":8},{"range":[4,5],"advance":8}],
            "constructs":[ruby],"alignment":null});
        let document = json!({"writing_mode":"horizontal-tb","line_extent":32,"blocks":[measured_block("p",&text)]});
        check_document_failure("document-ruby-range", &document, reason)?;
        text["line_extent"] = json!(32);
        check_paragraph_failure("paragraph-ruby-range", &text, reason)?;
    }
    Ok(())
}

#[test]
fn wire_document_checks_style_exclusions_after_profile_overrides() -> io::Result<()> {
    let grouped = "kinsoku.grouped_numeral_before_western";
    let relax = "kinsoku.relaxation_mechanism";
    let mut text = ruby_text();
    for style in [
        json!({"kinsoku.level":"very-strict"}),
        json!({"kinsoku.level":"very-strict", grouped:"unbreakable"}),
        json!({"kinsoku.level":"very-strict", relax:"matrix"}),
        json!({"kinsoku.level":"very-strict", grouped:"breakable", relax:"matrix"}),
        json!({"kinsoku.level":"very-strict", grouped:"unbreakable", relax:"reclassify"}),
    ] {
        text["style"] = style;
        for message in paragraph_inputs(&text)? {
            check_record_failure("excluded-settings", &message.to_string(), "invalid style")?;
        }
    }
    for profile in [
        "jlreq-2020",
        "book-2020",
        "magazine-2020",
        "jis-reading-2020",
        "newspaper-2020",
    ] {
        text["style"] = json!({"profile":profile,"kinsoku.level":"very-strict",grouped:"unbreakable",relax:"matrix"});
        for message in paragraph_inputs(&text)? {
            let output =
                document_exchange("compatible-settings", format!("{message}\n").as_bytes())?;
            if output.status.code() != Some(0)
                || !output.stderr.is_empty()
                || !parse_json(&utf8(&output.stdout))?["response"]["lines"][0].is_object()
            {
                return Err(io::Error::other(format!(
                    "expected a line for {message}, got {output:?}"
                )));
            }
        }
    }
    Ok(())
}

#[test]
fn wire_document_checks_style_exclusions_in_field_order() -> io::Result<()> {
    let mut text = ruby_text();
    text["style"] = json!({"profile":"book-2020","kinsoku.level":"very-strict"});
    text["breaks"] = json!([{"kind":"mandatory","offset":1},{"kind":"allowed","offset":1}]);
    for message in paragraph_inputs(&text)? {
        check_record_failure(
            "style-before-duplicate",
            &message.to_string(),
            "invalid style",
        )?;
    }
    text["first_line_indent"] = json!(32);
    for message in paragraph_inputs(&text)? {
        check_record_failure(
            "indent-before-style",
            &message.to_string(),
            "invalid first_line_indent",
        )?;
    }
    let mut body = page_request("horizontal-tb", [8, 4, 8, 1], [4, 0]);
    let mut note = footnote("n", "missing", 1);
    note["text"]["style"] = text["style"].clone();
    body["blocks"] = json!([one_cell("body")]);
    body["notes"] = json!([note]);
    check_document_failure("style-before-reference", &body, "invalid style")
}

#[test]
fn wire_document_checks_paragraph_settings_before_builder_constraints() -> io::Result<()> {
    for (fields, reason) in invalid_paragraph_settings() {
        let mut request = json!({
            "source":"A日", "size":{"inline":8,"block":8}, "frame":"full-em",
            "clusters":[{"range":[0,1],"advance":8},{"range":[1,4],"advance":8}], "line_extent":16
        });
        request
            .as_object_mut()
            .expect("request")
            .extend(fields.as_object().expect("changed fields").clone());
        check_paragraph_failure("bad-settings", &request, reason)?;
    }
    Ok(())
}

fn check_input_error(text: &Value, reason: &str) -> io::Result<()> {
    let first = empty_request(b"ok");
    let before = document_exchange("constraint-prefix", &first)?;
    for message in paragraph_inputs(text)? {
        let input = [&first[..], format!("{message}\n").as_bytes(), &first].concat();
        let output = document_exchange("paragraph-constraints", &input)?;
        if before.status.code() != Some(0)
            || output.status.code() != Some(2)
            || output.stdout != before.stdout
            || utf8(&output.stderr) != format!("jlreq: input.{reason}\n")
        {
            return Err(io::Error::other(format!(
                "expected {reason} for {message}, got {output:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn wire_document_reports_the_first_invalid_paragraph_constraint() -> io::Result<()> {
    let split = json!({"offset":2,"kind":"mandatory"});
    let stop = |position: i32| json!({"position":position,"alignment":"end"});
    let furiwake =
        |columns: i32| json!({"kind":"furiwake","range":[0,3],"columns":columns,"line_gap":0});
    for (settings, reason) in [
        (
            json!({"constructs":[{"kind":"formula","range":[0,1]}],"breaks":[split,split]}),
            "construct-splits-cluster: construct endpoints must be shaped-cluster boundaries",
        ),
        (
            json!({"constructs":[{"kind":"formula","range":[2,5]},{"kind":"formula","range":[0,3]}],"breaks":[split,split]}),
            "crossing-constructs: inline construct ranges may nest or be disjoint, but may not cross",
        ),
        (
            json!({"breaks":[split,split,{"offset":1,"kind":"allowed"}]}),
            "break-splits-cluster: break offsets must be shaped-cluster boundaries",
        ),
        (
            json!({"breaks":[split,{"offset":3,"kind":"allowed"},split],"constructs":[furiwake(3)]}),
            "duplicate-break: each byte offset may carry only one break kind",
        ),
        (
            json!({"constructs":[furiwake(3)]}),
            "furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster",
        ),
        (
            json!({"constructs":[furiwake(2)]}),
            "furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines",
        ),
        (
            json!({"tab_stops":[stop(8),stop(8),stop(32)]}),
            "tab-stop-outside-line: tab stops must be inside the line extent",
        ),
        (
            json!({"tab_stops":[stop(16),stop(8),stop(16)]}),
            "duplicate-tab-stop: tab stop positions must be unique",
        ),
        (
            json!({"constructs":[{"kind":"tate-chu-yoko","range":[0,3]}],"breaks":[split]}),
            "insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line",
        ),
    ] {
        let mut text = json!({"source":"abc\tz","size":{"inline":8,"block":8},"frame":"proportional",
            "clusters":[{"range":[0,2],"advance":8},{"range":[2,3],"advance":8},
                        {"range":[3,4],"advance":8},{"range":[4,5],"advance":8}]});
        text.as_object_mut()
            .expect("text")
            .extend(settings.as_object().expect("settings").clone());
        check_input_error(&text, reason)?;
    }
    Ok(())
}

fn check_document_failure(label: &str, request: &Value, reason: &str) -> io::Result<()> {
    let line = document_message("bad", "request", request);
    check_record_failure(label, &line.to_string(), reason)
}

#[test]
fn wire_document_checks_page_dimensions_before_content_and_references() -> io::Result<()> {
    let mode = "horizontal-tb";
    let line = "invalid line_extent";
    let either = "expected a page grid or a line extent";
    let extra = "unexpected document field";
    for (request, reason) in [
        (json!({"blocks":[],"unknown":1}), extra),
        (json!({"blocks":[]}), "writing_mode must be a string"),
        (
            json!({"writing_mode":null}),
            "writing_mode must be a string",
        ),
        (
            json!({"writing_mode":"unknown","blocks":0}),
            "invalid writing_mode",
        ),
        (json!({"writing_mode":mode,"blocks":[]}), either),
        (
            json!({"writing_mode":mode,"page":null,"line_extent":0}),
            either,
        ),
        (json!({"writing_mode":mode,"line_extent":0}), line),
        (
            json!({"writing_mode":mode,"line_extent":2_147_483_648_i64}),
            line,
        ),
        (json!({"writing_mode":mode,"page":null}), "invalid page"),
        (
            json!({"writing_mode":mode,"page":{"unknown":0}}),
            "invalid page",
        ),
        (
            json!({"writing_mode":mode,"line_extent":16}),
            "invalid blocks",
        ),
        (
            json!({"writing_mode":mode,"line_extent":16,"blocks":null,"notes":12}),
            "invalid blocks",
        ),
    ] {
        check_document_failure("document-fields", &request, reason)?;
    }
    Ok(())
}

#[test]
fn wire_document_checks_page_counts_gaps_and_array_types() -> io::Result<()> {
    let mode = "horizontal-tb";
    for (changes, reason) in [
        (json!({"em":0,"characters_per_line":-1}), "invalid page em"),
        (
            json!({"characters_per_line":false,"columns":0}),
            "invalid page characters_per_line",
        ),
        (
            json!({"lines_per_column":null,"columns":0}),
            "invalid page lines_per_column",
        ),
        (json!({"columns":0,"line_gap":-1}), "invalid page columns"),
        (
            json!({"line_gap":-1,"column_gap":null}),
            "invalid page line_gap",
        ),
        (
            json!({"column_gap":2_147_483_648_i64}),
            "invalid page column_gap",
        ),
        (
            json!({"em":2_147_483_647,"column_gap":-1}),
            "invalid page column_gap",
        ),
        (json!({"em":2_147_483_647}), "page dimension exceeds i32"),
        (json!({"columns":900_000_000}), "page dimension exceeds i32"),
        (
            json!({"line_gap":2_147_483_647}),
            "page dimension exceeds i32",
        ),
    ] {
        let mut body = page_request(mode, [8, 3, 2, 1], [4, 8]);
        body["page"]
            .as_object_mut()
            .expect("page")
            .extend(changes.as_object().expect("changes").clone());
        body["blocks"] = json!(false);
        check_document_failure("page-fields", &body, reason)?;
    }
    for (changes, reason) in [
        (json!({"notes":null,"illustrations":true}), "invalid notes"),
        (
            json!({"illustrations":{},"tables":42}),
            "invalid illustrations",
        ),
        (json!({"tables":false}), "invalid tables"),
    ] {
        let mut body = page_request(mode, [8, 3, 2, 1], [4, 8]);
        body["blocks"] = json!([one_cell("p"), one_cell("p")]);
        body.as_object_mut()
            .expect("document")
            .extend(changes.as_object().expect("changes").clone());
        check_document_failure("page-fields", &body, reason)?;
    }
    Ok(())
}

#[test]
fn wire_document_requires_valid_blocks_before_resolving_names() -> io::Result<()> {
    let invalid = "invalid block";
    for (changes, reason) in [
        (json!({"kind":"panel","id":null}), invalid),
        (json!({"kind":"paragraph","line_span":1}), invalid),
        (json!({"kind":"heading","line_span":0,"id":0}), invalid),
        (
            json!({"kind":"heading","line_span":3,"break_before":"next"}),
            invalid,
        ),
        (
            json!({"kind":"heading","line_span":3,"even_page_end":false}),
            invalid,
        ),
        (json!({"id":"","text":false}), "invalid block id"),
        (json!({"text":false}), "invalid block text"),
        (
            json!({"text":{"writing_mode":"horizontal-tb"}}),
            "invalid block text",
        ),
        (json!({"text":{"line_extent":12}}), "invalid block text"),
        (
            json!({"text":{"source":null}}),
            "request source must be a string",
        ),
    ] {
        let mut body = page_request("vertical-rl", [8, 4, 12, 1], [3, 0]);
        let mut block = one_cell("p");
        block
            .as_object_mut()
            .expect("block")
            .extend(changes.as_object().expect("changes").clone());
        body["blocks"] = json!([one_cell("p"), block]);
        check_document_failure("bad-block-header", &body, reason)?;
    }
    for (field, value, reason) in [
        (
            "clusters",
            json!([{"range":[0,2],"advance":8}]),
            "invalid request clusters",
        ),
        (
            "breaks",
            json!([{"offset":0,"kind":"allowed"}]),
            "invalid breaks",
        ),
        ("first_line_indent", json!(32), "invalid first_line_indent"),
        ("style", json!({"unknown":"true"}), "invalid style"),
        (
            "tab_stops",
            json!([{"position":0,"alignment":"end"}]),
            "invalid tab_stops",
        ),
    ] {
        let mut body = page_request("vertical-rl", [8, 4, 12, 1], [3, 0]);
        let mut block = heading_block(3, false);
        block["text"][field] = value;
        body["blocks"] = json!([one_cell("heading"), block]);
        check_document_failure("bad-block-settings", &body, reason)?;
    }
    let mut continuous =
        json!({"writing_mode":"horizontal-tb","line_extent":32,"blocks":[heading_block(2,false)]});
    check_document_failure(
        "heading-grid",
        &continuous,
        "a block heading needs a page grid",
    )?;
    continuous["notes"] = json!([footnote("n", "heading", 1)]);
    check_document_failure(
        "heading-grid",
        &continuous,
        "a footnote requires a horizontal page",
    )?;
    Ok(())
}

#[test]
fn wire_document_requires_valid_notes_before_resolving_names() -> io::Result<()> {
    let mut request = page_request("horizontal-tb", [8, 4, 12, 1], [3, 0]);
    request["blocks"] = json!([one_cell("p"), one_cell("p")]);
    for (field, value) in [
        ("id", json!("")),
        ("kind", json!("foot")),
        ("anchor", json!({"block_id":"","offset":0})),
        ("anchor", json!({"block_id":"p","offset":-1})),
        ("anchor", json!({"block_id":"p","offset":0,"unknown":2})),
        ("text", json!({"size":{"inline":0}})),
    ] {
        let mut note = footnote("n", "missing", 1);
        note[field] = value;
        request["notes"] = json!([note]);
        check_document_failure("bad-note", &request, "invalid footnote")?;
    }
    request["notes"] = json!([footnote("n", "missing", 0)]);
    check_document_failure("bad-note", &request, "invalid footnote")?;
    for (field, value, reason) in [
        ("line_extent", json!(16), "invalid block text"),
        (
            "breaks",
            json!([{"kind":"allowed","offset":0}]),
            "invalid breaks",
        ),
        ("first_line_indent", json!(30), "invalid first_line_indent"),
        (
            "clusters",
            json!([{"range":[0,4],"advance":6}]),
            "invalid request clusters",
        ),
    ] {
        let mut note = footnote("n", "missing", 1);
        note["text"][field] = value;
        request["notes"] = json!([note]);
        check_document_failure("bad-note", &request, reason)?;
    }
    request["writing_mode"] = json!("vertical-rl");
    check_document_failure(
        "bad-note",
        &request,
        "a footnote requires a horizontal page",
    )?;
    Ok(())
}

#[test]
fn wire_document_requires_valid_illustrations_and_tables_before_resolving_names() -> io::Result<()>
{
    let mut request = page_request("horizontal-tb", [8, 4, 12, 1], [3, 0]);
    let anchor = json!({"block_id":"missing","offset":0});
    let plate = json!({"id":"p","anchor":anchor,"size":{"inline":8,"block":8}});
    let table = json!({"id":"p","anchor":anchor,"inline":8,"rows":[8]});
    request["blocks"] = json!([one_cell("p")]);
    request["tables"] = json!([false]);
    for (field, value) in [
        ("id", json!("")),
        ("extra", json!(1)),
        ("anchor", json!({"block_id":"","offset":0})),
        ("anchor", json!({"block_id":"p","offset":null})),
        ("size", json!({"inline":0,"block":8})),
        ("weight", json!([1, 0])),
        ("weight", json!([1, 2, 3])),
        ("wrap", json!({"side":"bottom"})),
        ("wrap", json!({"side":"inline-start","minimum_cells":0})),
        ("wrap", json!({"side":"inline-start","gap":-1})),
    ] {
        let mut invalid = plate.clone();
        invalid[field] = value;
        request["illustrations"] = json!([invalid]);
        check_document_failure("bad-illustration", &request, "invalid illustration")?;
    }
    request["illustrations"] = json!([plate]);
    for (field, value) in [
        ("id", json!("")),
        ("anchor", json!({"block_id":"","offset":0})),
        ("rows", json!([])),
        ("rows", json!([1, 0])),
        ("inline", json!(0)),
        ("gap", json!(-1)),
        ("header", json!([false])),
        ("caption", json!([null])),
        ("repeat_header", json!("once")),
        ("split_rule", json!([])),
    ] {
        let mut invalid = table.clone();
        invalid[field] = value;
        request["tables"] = json!([invalid]);
        check_document_failure("bad-table", &request, "invalid table")?;
    }
    let mut continuous = json!({"writing_mode":"vertical-rl","line_extent":24,
        "blocks":[],"illustrations":[plate],"tables":[table]});
    check_document_failure(
        "object-pages",
        &continuous,
        "an illustration requires a page",
    )?;
    continuous["illustrations"] = json!([]);
    check_document_failure("object-pages", &continuous, "a table requires a page")?;
    Ok(())
}

#[test]
fn wire_document_checks_wide_offsets_only_after_names_and_field_bounds() {
    let good = document_message(
        "ok",
        "request",
        &page_request("horizontal-tb", [8, 4, 4, 1], [4, 8]),
    );
    let first =
        document_exchange("offset-prefix", format!("{good}\n").as_bytes()).expect("valid page");
    assert_eq!(first.status.code(), Some(0));
    let duplicate = "duplicate block identifier";
    let picture = "an illustration must reference the start of a body cluster";
    let table = "a table must reference the start of a body cluster";
    let note = "a footnote must reference the start of a body cluster";
    for (p, t, n, identifier, reason) in [
        (i64::MAX, i64::MAX, i64::MAX, "n", picture),
        (0, i64::MAX, i64::MAX, "n", table),
        (0, 0, i64::MAX, "n", note),
        (4_294_967_296, 1, 2, "p", duplicate),
        (1, 0, 0, "table", duplicate),
        (0, 2, 3, "n", table),
        (3, 0, 0, "n", picture),
    ] {
        let mut request = page_request("horizontal-tb", [8, 4, 4, 1], [4, 8]);
        request["blocks"] = json!([one_cell("p")]);
        request["illustrations"] = json!([{"id":"plate","anchor":{"block_id":"p","offset":p},"size":{"inline":8,"block":8}}]);
        request["tables"] =
            json!([{"id":"table","anchor":{"block_id":"p","offset":t},"inline":8,"rows":[8]}]);
        request["notes"] = json!([footnote(identifier, "p", 1)]);
        request["notes"][0]["anchor"]["offset"] = json!(n);
        let invalid = document_message("invalid", "request", &request);
        let output = document_exchange(
            "offset-checks",
            format!("{good}\n{invalid}\n{good}\n").as_bytes(),
        )
        .expect("wide offset");
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(output.stdout, first.stdout);
        assert_eq!(utf8(&output.stderr), format!("jlreq: {reason}\n"));
    }
}

#[test]
fn wire_document_reserves_the_whole_measured_depth_before_a_column_break() {
    let mut block = one_cell("tall");
    block["text"]["size"]["block"] = json!(16);
    for columns in [1, 2] {
        let mut request = page_request("horizontal-tb", [8, 4, 3, columns], [4, 4]);
        request["blocks"] = json!([block, one_cell("second"), one_cell("last")]);
        let body = document_body("reserved-depth", &request).expect("three measured lines");
        let rows = body["lines"].as_array().expect("lines");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["y"], 0);
        assert_eq!(rows[1]["y"], 24);
        assert_eq!(rows[2]["y"], 0);
        assert_eq!(rows[2]["page"], if columns == 1 { 2 } else { 1 });
        assert_eq!(rows[2]["column"], i32::from(columns != 1));
    }
    let mut request = page_request("horizontal-tb", [8, 4, 3, 1], [4, 4]);
    block["text"]["size"]["block"] = json!(33);
    request["blocks"] = json!([block]);
    let body = document_body("line-too-deep", &request).expect("bounded refusal");
    assert_eq!(
        body,
        json!({"refusal":{"block_id":"tall","code":"layout.line-does-not-fit","range":[0,3]}})
    );
}

#[test]
fn wire_document_prices_each_short_end_of_a_split_paragraph() {
    let mut pair = wrap_paragraph(2);
    pair["text"]["breaks"] = json!([{"offset":3,"kind":"mandatory"}]);
    for (mode, columns) in [("horizontal-tb", 1), ("vertical-rl", 2)] {
        for (head, tail, split) in [
            (1, 1, true),
            (2, 1, false),
            (1, 2, false),
            (2, 2, false),
            (65_535, 65_535, false),
        ] {
            let mut request = page_request(mode, [8, 4, 2, columns], [4, 4]);
            request["page"]["orphan_minimum_lines"] = json!(head);
            request["page"]["widow_minimum_lines"] = json!(tail);
            request["blocks"] = json!([one_cell("lead"), pair]);
            let body = document_body("short-paragraph", &request).expect("price a split");
            let rows = body["lines"].as_array().expect("three lines");
            assert_eq!(rows.len(), 3);
            let axis = if columns == 1 { "page" } else { "column" };
            assert_ne!(rows[0][axis], rows[2][axis]);
            assert_eq!(
                rows[0][axis] == rows[1][axis],
                split,
                "{mode} {head} {tail}"
            );
            assert_eq!(rows[1]["line"]["range"], json!([0, 3]));
            assert_eq!(rows[2]["line"]["range"], json!([3, 6]));
        }
    }
}

#[test]
fn wire_document_prices_a_short_last_page_before_comparing_slack() {
    let mut block = wrap_paragraph(4);
    block["text"]["breaks"] = json!([
        {"offset":3,"kind":"mandatory"},{"offset":6,"kind":"mandatory"},{"offset":9,"kind":"mandatory"}
    ]);
    let mut request = page_request("horizontal-tb", [8, 4, 3, 1], [4, 4]);
    request["blocks"] = json!([block]);
    for (tail, middle) in [(1, 1), (2, 2), (3, 2)] {
        request["page"]["widow_minimum_lines"] = json!(tail);
        let body = document_body("short-final-page", &request).expect("finish a paragraph");
        let rows = body["lines"].as_array().expect("four lines");
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[2]["page"], middle);
        assert_eq!(rows[1]["page"], if tail == 3 { 2 } else { 1 });
    }
}

#[test]
fn wire_document_prices_only_positive_line_minima() -> io::Result<()> {
    let mut request = page_request("horizontal-tb", [8, 4, 2, 1], [4, 4]);
    for (head, tail, field) in [
        (json!(0), json!(false), "orphan"),
        (json!(65_536), json!(1), "orphan"),
        (json!(1), json!(null), "widow"),
        (json!(1), json!(-1), "widow"),
        (json!(1), json!(65_536), "widow"),
    ] {
        request["page"]["orphan_minimum_lines"] = head;
        request["page"]["widow_minimum_lines"] = tail;
        check_document_failure(
            "paragraph-minima",
            &request,
            &format!("invalid page {field}_minimum_lines"),
        )?;
    }
    Ok(())
}

#[test]
fn wire_document_names_the_first_paragraph_that_cannot_be_placed() {
    let mut tall = wrap_paragraph(2);
    tall["text"]["size"]["block"] = json!(33);
    for mode in ["horizontal-tb", "vertical-rl"] {
        let mut request = page_request(mode, [8, 4, 3, 2], [4, 4]);
        let mut blank = wrap_paragraph(0);
        blank["id"] = json!("blank");
        request["blocks"] = json!([one_cell("opening"), blank, tall, one_cell("after")]);
        let expected =
            json!({"refusal":{"block_id":"p","code":"layout.line-does-not-fit","range":[0,6]}});
        let body = document_body("later-overflow", &request)
            .expect("report the deepest reachable paragraph");
        assert_eq!(body, expected);
        request["illustrations"] = json!([{
            "id":"margin","anchor":{"block_id":"opening","offset":0},
            "size":{"inline":8,"block":8},"wrap":{"side":"inline-start","minimum_cells":2}
        }]);
        let wrapped =
            document_body("overflow-after-image", &request).expect("keep the paragraph identity");
        assert_eq!(wrapped, expected);
    }
}

#[test]
fn wire_document_moves_the_whole_heading_to_avoid_a_short_first_column() {
    let mut pair = wrap_paragraph(2);
    pair["text"]["breaks"] = json!([{"offset":3,"kind":"mandatory"}]);
    for (mode, columns, axis) in [("horizontal-tb", 1, "page"), ("vertical-rl", 2, "column")] {
        let mut request = page_request(mode, [8, 4, 4, columns], [4, 4]);
        request["blocks"] = json!([one_cell("lead"), heading_block(2, false), pair]);
        for (orphan, split) in [(1, true), (2, false)] {
            request["page"]["orphan_minimum_lines"] = json!(orphan);
            let body = document_body("heading-and-first-lines", &request).expect("keep the title");
            let lines = body["lines"].as_array().expect("placed heading and text");
            assert_eq!(lines.len(), 4);
            assert_eq!(lines[1][axis], lines[2][axis]);
            assert_eq!(lines[0][axis] == lines[1][axis], split, "{mode} {orphan}");
            assert_ne!(lines[0][axis], lines[3][axis]);
        }
    }
}

#[test]
fn wire_document_reserves_every_heading_line_before_wrapping_the_following_text() {
    let mut request = page_request("horizontal-tb", [8, 4, 6, 1], [4, 0]);
    let mut title = heading_block(3, false);
    title["text"] = wrap_paragraph(2)["text"].clone();
    title["text"]["breaks"] = json!([{"offset":3,"kind":"mandatory"}]);
    request["blocks"] = json!([one_cell("front"), title, wrap_paragraph(6)]);
    request["illustrations"] = json!([{
        "id":"plate","anchor":{"block_id":"p","offset":0},
        "size":{"inline":8,"block":8},"wrap":{"side":"inline-start","minimum_cells":2}
    }]);
    let result =
        document_body("title-before-plate", &request).expect("reserve title before a picture");
    let rows = result["lines"]
        .as_array()
        .expect("heading, illustration and body");
    let actual = rows
        .iter()
        .map(|row| json!([row["block_id"], row["x"], row["y"]]))
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        [
            json!(["front", 0, 0]),
            json!(["heading", 0, 18]),
            json!(["heading", 0, 30]),
            json!(["plate", 0, 48]),
            json!(["p", 16, 48]),
            json!(["p", 0, 60])
        ]
    );
    assert_eq!(rows[4]["line"]["range"], json!([0, 6]));
    assert_eq!(rows[5]["line"]["range"], json!([6, 18]));
    request["blocks"][1]["line_span"] = json!(1);
    let rejected = document_body("short-title", &request).expect("a title cannot be split");
    assert_eq!(
        rejected,
        json!({"refusal":{"block_id":"heading","code":"layout.heading-does-not-fit","range":[0,6]}})
    );
}

#[test]
fn wire_document_fills_each_vertical_column_before_a_forced_page_start() {
    for (mode, columns) in [
        ("vertical-rl", [0, 0, 0, 0, 1]),
        ("horizontal-tb", [0, 0, 0, 1, 1]),
    ] {
        let mut request = page_request(mode, [8, 3, 4, 2], [2, 4]);
        let mut title = heading_block(2, false);
        title["break_before"] = json!("page");
        let mut blocks = (0..5)
            .map(|i| one_cell(&format!("b{i}")))
            .collect::<Vec<_>>();
        blocks.push(title);
        blocks.push(one_cell("after"));
        request["blocks"] = Value::Array(blocks);
        let body = document_body("forced-page-fill", &request).expect("preserve column direction");
        let rows = body["lines"].as_array().expect("placed rows");
        for (row, column) in rows.iter().take(5).zip(columns) {
            assert_eq!(row["page"], 1);
            assert_eq!(row["column"], column, "{mode}");
        }
        assert_eq!(rows[5]["page"], 2);
        assert_eq!(rows[6]["page"], 2);
    }
}

#[test]
fn wire_document_fits_notes_under_illustrations_before_releasing_the_next_line() {
    for columns in [1, 2] {
        let mut request = page_request("horizontal-tb", [8, 4, 4, columns], [4, 8]);
        request["blocks"] = json!([wrap_paragraph(6)]);
        request["illustrations"] = json!([{
            "id":"figure","anchor":{"block_id":"p","offset":0},
            "size":{"inline":8,"block":20},"wrap":{"side":"inline-start","minimum_cells":2}
        }]);
        request["notes"] = json!([footnote("n", "p", 3)]);
        let response = document_body("wrapped-note", &request).expect("reserve both areas");
        let rows = response["lines"].as_array().expect("preserve the note");
        let coords = rows
            .iter()
            .map(|row| json!([row["block_id"], row["x"], row["y"]]))
            .collect::<Vec<_>>();
        let x = if columns == 1 { 0 } else { 40 };
        let note_x = if columns == 1 { 2 } else { 42 };
        let carry = if columns == 1 {
            json!([2, 0])
        } else {
            json!([1, 1])
        };
        assert_eq!(
            Value::Array(coords),
            json!([
                ["figure", 0, 0],
                ["p", 16, 0],
                ["n", 2, 29],
                ["n", 2, 38],
                ["p", x, 0],
                ["n", note_x, 38]
            ])
        );
        assert_eq!(rows[1]["line"]["range"], json!([0, 6]));
        assert_eq!(rows[4]["line"]["range"], json!([6, 18]));
        assert_eq!(rows[1]["measure"], 16);
        assert_eq!(rows[4]["measure"], 32);
        assert_eq!(rows[2]["footnote"]["rule"]["y"], 24);
        assert_eq!(rows[3]["footnote"]["next"], carry);
        assert_eq!(rows[5]["footnote"]["previous"], json!([1, 0]));
    }
}

#[test]
fn wire_document_prices_short_paragraphs_in_the_space_left_by_notes() {
    let mut request = page_request("horizontal-tb", [8, 4, 4, 1], [4, 0]);
    let mut pair = wrap_paragraph(2);
    pair["text"]["breaks"] = json!([{"offset":3,"kind":"mandatory"}]);
    request["blocks"] = json!([one_cell("lead"), pair]);
    request["notes"] = json!([footnote("n", "p", 2)]);
    for (orphan, first) in [(1, 1), (2, 2)] {
        request["page"]["orphan_minimum_lines"] = json!(orphan);
        let response =
            document_body("footnote-and-orphan", &request).expect("compare legal breaks");
        let rows = response["lines"].as_array().expect("body and notes");
        let placed = rows
            .iter()
            .map(|row| json!([row["block_id"], row["page"]]))
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 5);
        assert_eq!(placed[0], json!(["lead", 1]));
        assert_eq!(placed[1], json!(["p", first]));
        assert_eq!(
            placed
                .iter()
                .filter(|row| **row == json!(["n", first]))
                .count(),
            2
        );
        assert!(placed.contains(&json!(["p", 2])));
    }
}

#[test]
fn wire_document_splits_a_table_between_a_wrapped_figure_and_footnotes() {
    let anchor = json!({"block_id":"p","offset":0});
    let mut request = page_request("horizontal-tb", [8, 4, 5, 2], [4, 8]);
    request["blocks"] = json!([wrap_paragraph(6)]);
    request["illustrations"] = json!([{
        "id":"figure","anchor":anchor,"size":{"inline":8,"block":20},
        "wrap":{"side":"inline-start","minimum_cells":2}
    }]);
    request["notes"] = json!([footnote("n", "p", 1)]);
    request["tables"] =
        json!([{"id":"t","anchor":anchor,"inline":32,"rows":[10,10,10,10],"header":[4]}]);
    let response =
        document_body("table-inside-wrapped-column", &request).expect("reserve all marked objects");
    let rows = response["lines"]
        .as_array()
        .expect("place both table fragments");
    let coords = rows
        .iter()
        .map(|row| json!([row["block_id"], row["x"], row["y"]]))
        .collect::<Vec<_>>();
    assert_eq!(
        Value::Array(coords),
        json!([
            ["figure", 0, 0],
            ["p", 16, 0],
            ["t", 0, 24],
            ["n", 2, 50],
            ["t", 40, 0],
            ["p", 40, 48]
        ])
    );
    assert_eq!(rows[1]["line"]["range"], json!([0, 6]));
    assert_eq!(rows[2]["table"]["rows"], json!([0, 1]));
    assert_eq!(rows[2]["table"]["next"], json!([1, 1]));
    assert_eq!(rows[3]["footnote"]["rule"]["y"], 45);
    assert_eq!(rows[4]["table"]["rows"], json!([1, 4]));
    assert_eq!(rows[4]["table"]["header"], true);
    assert_eq!(rows[4]["table"]["previous"], json!([1, 0]));
    assert_eq!(rows[5]["measure"], 32);
}

#[test]
fn wire_document_counts_a_table_continuation_as_a_paragraph_split() {
    let mut pair = wrap_paragraph(2);
    pair["text"]["breaks"] = json!([{"offset":3,"kind":"mandatory"}]);
    for mode in ["horizontal-tb", "vertical-rl"] {
        let mut request = page_request(mode, [8, 4, 4, 1], [4, 0]);
        request["blocks"] = json!([one_cell("lead"), one_cell("prior"), pair]);
        request["tables"] =
            json!([{"id":"t","anchor":{"block_id":"p","offset":0},"inline":32,"rows":[8,8]}]);
        request["page"]["orphan_minimum_lines"] = json!(2);
        let response =
            document_body("table-break", &request).expect("price the split at the table");
        let rows = response["lines"]
            .as_array()
            .expect("place a whole paragraph");
        let placed = rows
            .iter()
            .map(|row| json!([row["block_id"], row["page"]]))
            .collect::<Vec<_>>();
        assert_eq!(
            Value::Array(placed),
            json!([["lead", 1], ["prior", 1], ["p", 2], ["t", 2], ["p", 2]])
        );
        assert_eq!(rows[3]["table"]["rows"], json!([0, 2]));
    }
}

#[test]
fn wire_document_distinguishes_a_blocked_continuation_from_an_unplaced_body() {
    let mut request = page_request("horizontal-tb", [8, 4, 4, 1], [0, 0]);
    let mark = json!({"block_id":"p","offset":0});
    let small = json!({"id":"safe","anchor":mark,"inline":32,"rows":[4],"header":[4]});
    let large = json!({"id":"bad","anchor":mark,"inline":32,"rows":[4,30],"header":[4]});
    request["blocks"] = json!([one_cell("first"), one_cell("p")]);
    request["tables"] = json!([small, large]);
    let bad =
        json!({"refusal":{"block_id":"bad","code":"layout.table-does-not-fit","range":[0,0]}});
    let refusal =
        document_body("second-table-blocked", &request).expect("identify the failed continuation");
    assert_eq!(refusal, bad);
    request["writing_mode"] = json!("vertical-rl");
    let body =
        document_body("second-table-odd-page", &request).expect("omit a continuation header");
    let rows = body["lines"].as_array().expect("keep both tables");
    assert_eq!(
        rows.last().expect("continued table")["table"]["header"],
        false
    );
}

#[test]
fn wire_document_rejects_a_deep_body_before_releasing_a_table() {
    let mut request = page_request("vertical-rl", [8, 4, 4, 1], [0, 0]);
    request["blocks"] = json!([one_cell("first"), one_cell("p")]);
    request["tables"] = json!([{"id":"safe","anchor":{"block_id":"p","offset":0},"inline":32,"rows":[4],"header":[4]}]);
    request["blocks"][1]["text"]["size"]["block"] = json!(33);
    let body = document_body("body-before-table", &request).expect("too deep to reach the anchor");
    assert_eq!(
        body,
        json!({"refusal":{"block_id":"p","code":"layout.line-does-not-fit","range":[0,3]}})
    );
}

#[test]
fn wire_document_checks_table_headers_first_rows_and_later_rows_before_search() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        let mut request = page_request(mode, [8, 4, 4, 1], [0, 0]);
        request["blocks"] = json!([one_cell("a"), one_cell("b")]);
        request["tables"] = json!([
            {"id":"first","anchor":{"block_id":"b","offset":0},"inline":32,
             "caption":[2,6],"header":[4,4],"rows":[16],"gap":1},
            {"id":"wide","anchor":{"block_id":"a","offset":0},"inline":33,"rows":[1]}
        ]);
        for (id, rows, rejected) in [
            ("exact-group", json!([16]), "wide"),
            ("excess-group", json!([17]), "first"),
            ("later-exact", json!([16, 32]), "wide"),
            ("later-excess", json!([16, 33]), "first"),
        ] {
            request["tables"][0]["rows"] = rows;
            let record =
                checked_document_record(id, &request).expect("validate the first failed table");
            assert_eq!(
                record["expected"],
                json!({"refusal":{"block_id":rejected,"code":"layout.table-does-not-fit","range":[0,0]}})
            );
        }
        request["tables"][0]["rows"] = json!([1]);
        request["tables"][0]["caption"] = json!([i32::MAX, i32::MAX]);
        let record =
            checked_document_record("wide-caption-sum", &request).expect("reject the wide sum");
        assert_eq!(record["expected"]["refusal"]["block_id"], "first");
    }
}

#[test]
fn wire_document_checks_static_table_dimensions_before_continuation_fit() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        let mut request = page_request(mode, [8, 4, 4, 1], [0, 0]);
        request["blocks"] = json!([one_cell("a"), one_cell("b")]);
        request["tables"] = json!([
            {"id":"adaptive","anchor":{"block_id":"a","offset":0},"inline":32,"rows":[4,30],"header":[4]},
            {"id":"wide","anchor":{"block_id":"b","offset":0},"inline":33,"rows":[4]}
        ]);
        let bad =
            json!({"refusal":{"block_id":"wide","code":"layout.table-does-not-fit","range":[0,0]}});
        assert_eq!(
            document_body("fixed-width-before-search", &request).expect("check widths"),
            bad
        );
        request["tables"][0]["inline"] = json!(33);
        request["tables"][0]["anchor"]["block_id"] = json!("b");
        request["tables"][1]["anchor"]["block_id"] = json!("a");
        let first = json!({"refusal":{"block_id":"adaptive","code":"layout.table-does-not-fit","range":[0,0]}});
        assert_eq!(
            document_body("widths-in-request-order", &request).expect("first width"),
            first
        );
    }
}

fn measured_labels() -> Value {
    json!({
        "odd_head":{"text":"節","size":{"inline":12,"block":5}},
        "even_head":{"text":"章","size":{"inline":9,"block":6}},
        "page_number":{"inline":6,"block":4},
    })
}

#[test]
fn wire_document_places_labels_on_the_outer_edge_of_each_leaf() {
    for (mode, odd, even, folio, head_y, number_y) in [
        ("horizontal-tb", 36, 0, [42, 0], -17, 40),
        ("vertical-rl", 8, 11, [8, 14], -13, 56),
    ] {
        let mut request = page_request(mode, [8, 6, 3, 1], [2, 4]);
        request["page"]["labels"] = measured_labels();
        request["blocks"] = Value::Array((0..7).map(|i| one_cell(&format!("p{i}"))).collect());
        let result = document_body("label-edge", &request).expect("three numbered pages");
        let [front, back] = folio;
        for (spread, leaf, number, text, width, depth, x, y, nx) in [
            (0, 0, "1", "節", 12, 5, odd, head_y, front),
            (1, 0, "2", "章", 9, 6, even, head_y - 1, back),
            (1, 1, "3", "節", 12, 5, odd, head_y, front),
        ] {
            let page = &result["spreads"][spread]["pages"][leaf];
            assert_eq!(
                page["running_head"],
                json!({"text":text,"writing_mode":"horizontal-tb",
                "size":{"inline":width,"block":depth},"x":x,"y":y})
            );
            assert_eq!(
                page["page_number"],
                json!({"text":number,"writing_mode":"horizontal-tb",
                "size":{"inline":6,"block":4},"x":nx,"y":number_y})
            );
        }
    }
}

#[test]
fn wire_document_places_labels_only_on_printed_pages_of_the_selected_parity() {
    let mut request = page_request("horizontal-tb", [8, 6, 3, 1], [2, 4]);
    let mut labels = measured_labels();
    labels.as_object_mut().expect("labels").remove("even_head");
    request["page"]["labels"] = labels;
    let mut title = heading_block(2, false);
    title["break_before"] = json!("verso");
    request["blocks"] = json!([title, one_cell("p"), one_cell("q")]);
    let result = document_body("label-parity", &request).expect("blank before a verso heading");
    let blank = &result["spreads"][0]["pages"][0];
    assert_eq!(blank, &json!({"number":1,"side":"right","columns":[]}));
    let pair = &result["spreads"][1]["pages"];
    assert!(pair[0].get("running_head").is_none());
    assert_eq!(pair[0]["page_number"]["text"], "2");
    assert_eq!(pair[1]["running_head"]["text"], "節");
    assert_eq!(pair[1]["page_number"]["text"], "3");
}

#[test]
fn wire_document_places_labels_after_validating_measured_runs() {
    let mut request = page_request("horizontal-tb", [8, 6, 3, 1], [2, 4]);
    request["blocks"] = json!([one_cell("p")]);
    for invalid in [
        Value::Null,
        json!({}),
        json!({"even_head":measured_labels()["even_head"]}),
        json!({"odd_head":{"text":"","size":{"inline":1,"block":1}}}),
        json!({"odd_head":{"text":"章","size":{"inline":2,"block":0}}}),
        json!({"page_number":{"inline":8,"block":3,"text":"1"}}),
        json!({"page_number":{"inline":2_147_483_648_i64,"block":8}}),
        json!({"unmeasured":"章"}),
    ] {
        request["page"]["labels"] = invalid;
        check_document_failure("label-fields", &request, "invalid page labels")
            .expect("invalid label request");
    }
    request["page"]["labels"] = measured_labels();
    request["page"]["labels"]["odd_head"]["size"]["inline"] = json!(49);
    let response = document_body("label-refusal", &request).expect("oversize label");
    assert_eq!(
        response,
        json!({"refusal":{"block_id":"p","code":"layout.label-does-not-fit","range":[0,0]}})
    );
}

#[test]
fn wire_document_respects_label_positions_and_pair_spacing() {
    for (mode, head, number, gap, inset, narrow, odd, even) in [
        (
            "horizontal-tb",
            "top-outer",
            "top-outer",
            12,
            false,
            false,
            [84, -17, 106, -16],
            [18, -18, 0, -16],
        ),
        (
            "horizontal-tb",
            "bottom-outer",
            "bottom-outer",
            13,
            true,
            true,
            [78, 81, 98, 81],
            [23, 81, 8, 81],
        ),
        (
            "vertical-rl",
            "bottom-center",
            "top-outer",
            8,
            false,
            false,
            [28, 120, 0, -12],
            [30, 120, 62, -12],
        ),
        (
            "vertical-rl",
            "top-outer",
            "top-center",
            9,
            true,
            true,
            [8, -14, 31, -13],
            [51, -15, 31, -13],
        ),
        (
            "vertical-rl",
            "fore-edge",
            "fore-edge",
            2,
            false,
            false,
            [-7, 32, -6, 66],
            [70, 32, 70, 66],
        ),
    ] {
        let mut request = page_request(mode, [8, 14, 7, 1], [2, 4]);
        let mut labels = measured_labels();
        labels["head_position"] = json!(head);
        labels["number_position"] = json!(number);
        labels["gap"] = json!(gap);
        labels["inset"] = json!(inset);
        labels["pair_spacing"] = json!(if narrow { "one-and-half" } else { "double" });
        request["page"]["labels"] = labels;
        request["blocks"] = Value::Array((0..8).map(|i| one_cell(&format!("p{i}"))).collect());
        let result = document_body("label-placements", &request).expect("placed pair");
        let direction = if head == "fore-edge" {
            "vertical-rl"
        } else {
            "horizontal-tb"
        };
        for (spread, [x, y, u, v]) in [odd, even].into_iter().enumerate() {
            let page = &result["spreads"][spread]["pages"][0];
            let title = &page["running_head"];
            let folio = &page["page_number"];
            assert_eq!(
                json!([title["x"], title["y"], folio["x"], folio["y"]]),
                json!([x, y, u, v]),
                "{mode} {head} {number} {spread}"
            );
            assert_eq!(title["writing_mode"], direction);
            assert_eq!(folio["writing_mode"], direction);
        }
    }
}

#[test]
fn wire_document_respects_label_clearance_and_checked_edges() {
    for (mode, choices) in [
        ("horizontal-tb", json!({"head_position":"fore-edge"})),
        ("horizontal-tb", json!({"gap":8})),
        ("vertical-rl", json!({"gap":7})),
        ("horizontal-tb", json!({"gap":2_147_483_647})),
        (
            "vertical-rl",
            json!({"head_position":"fore-edge","number_position":"fore-edge","gap":1}),
        ),
        (
            "vertical-rl",
            json!({"head_position":"fore-edge","number_position":"fore-edge"}),
        ),
        (
            "vertical-rl",
            json!({"head_position":"top-center","number_position":"top-center"}),
        ),
        (
            "horizontal-tb",
            json!({"head_position":"top-center","number_position":"top-outer","inset":true}),
        ),
    ] {
        let mut request = page_request(mode, [8, 4, 4, 1], [2, 4]);
        let mut labels = measured_labels();
        labels
            .as_object_mut()
            .expect("labels")
            .extend(choices.as_object().expect("choices").clone());
        request["page"]["labels"] = labels;
        request["blocks"] = json!([one_cell("p")]);
        let response = document_body("label-collision", &request).expect("label geometry");
        assert_eq!(
            response,
            json!({"refusal":{"block_id":"p","code":"layout.label-does-not-fit","range":[0,0]}})
        );
    }
    for choice in [
        json!({"head_position":"inside"}),
        json!({"number_position":null}),
        json!({"inset":0}),
        json!({"gap":-1}),
        json!({"pair_spacing":"single"}),
    ] {
        let mut request = page_request("horizontal-tb", [8, 4, 4, 1], [2, 4]);
        let mut labels = measured_labels();
        labels
            .as_object_mut()
            .expect("labels")
            .extend(choice.as_object().expect("choice").clone());
        request["page"]["labels"] = labels;
        check_document_failure("label-choices", &request, "invalid page labels")
            .expect("invalid label arm");
    }
}

#[test]
fn wire_document_orders_all_fields_and_references_before_paragraph_constraints() -> io::Result<()> {
    let check = |label: &str, body: &Value, reason: &str| {
        check_diagnostic(
            label,
            &document_message("bad", "request", body).to_string(),
            reason,
        )
    };
    let mut body = page_request("horizontal-tb", [8, 4, 8, 1], [4, 0]);
    let mut first = wrap_paragraph(2);
    let earlier = json!({"offset":3,"kind":"allowed"});
    first["text"]["breaks"] = json!([earlier, earlier]);
    body["blocks"] = json!([first, one_cell("other")]);
    body["notes"] = json!([footnote("n", "p", 1)]);
    let repeated = "input.duplicate-break: each byte offset may carry only one break kind";
    check("only-paragraph", &body, repeated)?;
    for (label, field, value, reason) in [
        (
            "duplicate-first",
            "/blocks/1/id",
            json!("p"),
            "duplicate block identifier",
        ),
        (
            "mark-first",
            "/notes/0/anchor/offset",
            json!(1),
            "a footnote must reference the start of a body cluster",
        ),
        (
            "depth-first",
            "/blocks/1/text/size/block",
            json!(0),
            "line 3: invalid size block",
        ),
        (
            "coverage-first",
            "/notes/0/text/clusters",
            json!([]),
            "line 3: invalid request clusters",
        ),
    ] {
        let mut invalid = body.clone();
        *invalid.pointer_mut(field).expect("fixture field") = value;
        check(label, &invalid, reason)?;
    }
    body["tables"] = json!("table");
    check("tables-first", &body, "line 3: invalid tables")?;
    body["blocks"] = json!([wrap_paragraph(1)]);
    body["notes"] = json!([footnote("n", "p", 2)]);
    body["notes"][0]["text"]["breaks"] = json!([earlier, earlier]);
    check("tables-before-note", &body, "line 3: invalid tables")?;
    body["tables"] = json!([]);
    check("only-note", &body, repeated)
}

#[test]
fn wire_document_rejects_invalid_paragraphs_even_after_a_refused_break() -> io::Result<()> {
    let mut body = page_request("horizontal-tb", [8, 4, 8, 1], [4, 0]);
    let mut split = wrap_paragraph(2);
    split["text"]["constructs"] = json!([{"kind":"formula","range":[0,6]}]);
    split["text"]["breaks"][0]["kind"] = json!("mandatory");
    let mut later = wrap_paragraph(2);
    later["id"] = json!("second");
    body["blocks"] = json!([split, later]);
    let expected =
        json!({"refusal":{"block_id":"p","code":"input.break-inside-construct","range":[3,3]}});
    let observed = document_body("only-refusal", &body)?;
    if observed != expected {
        return Err(io::Error::other(format!(
            "invalid refusal response {observed}"
        )));
    }
    let stop = "input.tab-stop-outside-line: tab stops must be inside the line extent";
    let duplicate = "input.duplicate-break: each byte offset may carry only one break kind";
    let invalid = json!([{"position":32,"alignment":"end"}]);
    let point = json!({"offset":3,"kind":"mandatory"});
    let repeated = json!([point, point]);
    let mut tabs = wrap_paragraph(2);
    tabs["text"]["tab_stops"] = invalid.clone();
    later["text"]["breaks"] = repeated.clone();
    for (label, first, second, reason) in [
        ("invalid-after-refusal", &split, &later, duplicate),
        ("tab-before-duplicate", &tabs, &later, stop),
    ] {
        body["blocks"] = json!([first, second]);
        check_diagnostic(
            label,
            &document_message(label, "request", &body).to_string(),
            reason,
        )?;
    }
    tabs["id"] = json!("second");
    body["blocks"] = json!([split, tabs]);
    check_diagnostic(
        "tab-after-refusal",
        &document_message("bad", "request", &body).to_string(),
        stop,
    )?;
    body["blocks"] = json!([split]);
    body["notes"] = json!([footnote("note", "p", 2)]);
    body["notes"][0]["text"]["tab_stops"] = invalid;
    check_diagnostic(
        "tab-in-note",
        &document_message("bad", "request", &body).to_string(),
        stop,
    )?;
    body["notes"][0]["text"]["breaks"] = repeated;
    check_diagnostic(
        "errors-in-note",
        &document_message("bad", "request", &body).to_string(),
        duplicate,
    )?;
    body["notes"][0]["text"]["tab_stops"] = json!([]);
    body["blocks"] = json!([wrap_paragraph(2)]);
    body["blocks"][0]["text"]["tab_stops"] = json!([{"position":32,"alignment":"end"}]);
    check_diagnostic(
        "body-before-note",
        &document_message("bad", "request", &body).to_string(),
        stop,
    )
}

#[test]
fn wire_document_reserves_relative_pictures_after_wrapped_text() {
    for (mode, cols, depth, placement, index, page, column, x, y, mark_column) in [
        ("horizontal-tb", 2, 20, "after-reference", 7, 1, 0, 8, 72, 0),
        ("horizontal-tb", 2, 66, "column-foot", 5, 1, 0, 8, 50, 1),
        ("horizontal-tb", 2, 67, "next-column", 11, 1, 1, 48, 0, 0),
        ("vertical-rl", 2, 66, "column-foot", 5, 1, 0, 0, 8, 1),
        ("vertical-rl", 1, 67, "next-column", 11, 2, 0, 49, 8, 0),
    ] {
        let mut request = illustrated_page(mode, cols, depth);
        let mut blocks = vec![wrap_paragraph(1)];
        blocks.extend((1..12).map(|i| one_cell(&format!("p{i}"))));
        request["blocks"] = Value::Array(blocks);
        request["illustrations"]
            .as_array_mut()
            .expect("relative plate")
            .push(json!({
                "id":"aside","anchor":{"block_id":"p","offset":0},"size":{"inline":8,"block":8},
                "wrap":{"side":"inline-start","gap":8,"minimum_cells":2}
            }));
        let answer =
            document_body("relative-after-wrapped", &request).expect("place both pictures");
        let rows = answer["lines"].as_array().expect("full layout");
        assert_eq!(rows.len(), 14);
        assert_eq!(rows[0]["block_id"], "aside");
        assert_eq!(rows[1]["measure"], 16);
        let plate = &rows[index];
        assert_eq!(plate["block_id"], "plate");
        assert_eq!(plate["illustration"]["placement"], placement);
        assert_eq!(
            json!([plate["page"], plate["column"], plate["x"], plate["y"]]),
            json!([page, column, x, y])
        );
        let text = rows
            .iter()
            .filter(|r| r["line"].is_object())
            .collect::<Vec<_>>();
        assert_eq!(text.len(), 12);
        for (i, line) in text.iter().enumerate().skip(1) {
            assert_eq!(line["block_id"], format!("p{i}"));
            assert_eq!(line["measure"], 32);
        }
        assert_eq!(text[5]["column"], mark_column);
    }
}

#[test]
fn wire_document_reserves_relative_pictures_after_deep_lines() {
    let mut request = illustrated_page("horizontal-tb", 2, 20);
    request["blocks"][0]["text"]["size"]["block"] = json!(16);
    let answer =
        document_body("relative-after-deep", &request).expect("account for measured depth");
    let rows = answer["lines"].as_array().expect("full layout");
    assert_eq!(rows.len(), 13);
    assert_eq!(rows[1]["y"], 24);
    assert!(rows[1].get("measure").is_none());
    assert_eq!(rows[6]["block_id"], "plate");
    assert_eq!(rows[6]["y"], 84);
}

#[test]
fn wire_document_breaks_equal_text_cuts_by_the_first_relative_picture() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for columns in [1, 2] {
            let mut page = page_request(mode, [8, 4, 6, columns], [0, 4]);
            let mark = json!({"block_id":"p","offset":9});
            let mut body = wrap_paragraph(4);
            for stop in body["text"]["breaks"]
                .as_array_mut()
                .expect("three internal breaks")
            {
                stop["kind"] = json!("mandatory");
            }
            page["blocks"] = json!([body]);
            page["illustrations"] =
                json!([{"id":"plate","anchor":mark,"size":{"inline":16,"block":24}}]);
            page["tables"] = json!([{"id":"rows","anchor":mark,"inline":32,"rows":[16,32]}]);
            let layout = document_body("equal-picture-cuts", &page).expect("break a tie");
            let rows = layout["lines"].as_array().expect("complete document");
            assert_eq!(rows.len(), 7);
            assert_eq!(rows[3]["block_id"], "plate");
            assert_eq!(rows[3]["illustration"]["placement"], "column-foot");
            assert_eq!(
                (rows[3]["page"].as_u64(), rows[3]["column"].as_u64()),
                (Some(1), Some(0))
            );
            assert_eq!(rows[4]["line"]["range"], json!([9, 12]));
            assert_eq!(rows[5]["table"]["rows"], json!([0, 1]));
            assert_eq!(rows[6]["table"]["rows"], json!([1, 2]));
        }
    }
}

#[test]
fn wire_document_starts_a_heading_after_a_reserved_column() {
    let mut text = wrap_paragraph(4);
    for at in text["text"]["breaks"]
        .as_array_mut()
        .expect("three internal breaks")
    {
        at["kind"] = json!("mandatory");
    }
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (start, cols, page) in [
            ("page", 1, 3),
            ("column", 1, 3),
            ("recto", 1, 3),
            ("verso", 1, 4),
            ("column", 2, 2),
            ("page", 2, 2),
        ] {
            let mut request = page_request(mode, [8, 4, 6, cols], [0, 4]);
            let mut head = heading_block(2, false);
            head["break_before"] = json!(start);
            request["blocks"] = json!([text, head, one_cell("after")]);
            request["illustrations"] = json!([{"id":"plate","anchor":{"block_id":"p","offset":9},
                "size":{"inline":16,"block":48}}]);
            let output = document_body("reserved-heading", &request)
                .expect("find a start after the illustration");
            let rows = output["lines"].as_array().expect("layout");
            assert_eq!(rows.len(), 7);
            for row in rows.iter().take(4) {
                assert_eq!(row["page"], 1);
                assert_eq!(row["column"], 0);
            }
            assert_eq!(rows[4]["illustration"]["placement"], "next-column");
            assert_eq!(rows[4]["page"], if cols == 1 { 2 } else { 1 });
            assert_eq!(rows[5]["block_id"], "heading");
            assert_eq!(rows[5]["page"], page);
            assert_eq!(rows[5]["column"], 0);
            assert_eq!(rows[6]["page"], page);
        }
    }
}

#[test]
fn wire_document_reports_the_first_unreachable_paragraph_before_an_unpaired_heading() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for kind in ["run-in-heading", "cut-in-heading"] {
            let mut request = page_request(mode, [8, 3, 4, 1], [0, 0]);
            let mut title = one_cell("a");
            title["kind"] = json!(kind);
            request["blocks"] = json!([one_cell("z"), title]);
            let check = |input: &Value, id: &str, block: &str, code: &str, end: usize| {
                let record = checked_document_record(id, input).expect("check the failed block");
                assert_eq!(
                    record["expected"],
                    json!({"refusal":{"block_id":block,"code":code,"range":[0,end]}})
                );
            };
            check(&request, "unpaired", "a", "layout.heading-does-not-fit", 3);
            request["blocks"][0]["text"]["size"]["block"] = json!(33);
            check(&request, "unreachable", "z", "layout.line-does-not-fit", 3);
            request["tables"] = json!([{"id":"t","anchor":{"block_id":"z","offset":0},
                "inline":25,"header":[4],"rows":[8,30]}]);
            check(&request, "too-wide", "t", "layout.table-does-not-fit", 0);
            request["tables"][0]["inline"] = json!(24);
            check(
                &request,
                "unreached-table",
                "z",
                "layout.line-does-not-fit",
                3,
            );
            request["blocks"][0]["text"]["size"]["block"] = json!(8);
            check(&request, "blocked-row", "t", "layout.table-does-not-fit", 0);
        }
    }
}

#[test]
fn wire_document_shares_run_in_headings_with_the_last_body_line() {
    for (mode, direction, cross) in [("horizontal-tb", "x", "y"), ("vertical-rl", "y", "x")] {
        let mut request = page_request(mode, [8, 4, 2, 1], [4, 0]);
        let mut title = wrap_paragraph(2);
        title["id"] = json!("title");
        title["kind"] = json!("run-in-heading");
        let mut body = wrap_paragraph(5);
        body["text"]["breaks"] = json!([{"offset":3,"kind":"mandatory"}]);
        request["blocks"] = json!([one_cell("front"), title, body]);
        let output = document_body("run-in-last", &request).expect("shared line");
        let lines = output["lines"].as_array().expect("rows");
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[1]["block_id"], "title");
        assert_eq!(lines[2]["block_id"], "p");
        assert_eq!(lines[2]["page"], 1);
        assert_eq!(lines[1][cross], lines[2][cross]);
        assert_eq!(lines[2][direction], 24);
        assert_eq!(lines[2]["measure"], 8);
        assert_eq!(lines[2]["line"]["range"], json!([0, 3]));
        assert_eq!(lines[3]["page"], 2);
        assert_eq!(lines[3]["measure"], 32);
        request["blocks"][1]["gap"] = json!(0);
        let flush = document_body("run-in-no-gap", &request).expect("flush line");
        assert_eq!(flush["lines"][2][direction], 16);
        assert_eq!(flush["lines"][2]["measure"], 16);
    }
}

#[test]
fn wire_document_shares_cut_in_headings_with_two_or_three_body_lines() {
    for (mode, direction, cross, first, second) in [
        ("horizontal-tb", "x", "y", 7, 17),
        ("vertical-rl", "y", "x", 29, 19),
    ] {
        let mut request = page_request(mode, [8, 16, 4, 1], [4, 0]);
        let mut title = wrap_paragraph(7);
        title["id"] = json!("head");
        title["kind"] = json!("cut-in-heading");
        let mut body = wrap_paragraph(4);
        body["text"]["breaks"] = json!([{"offset":3,"kind":"mandatory"},{"offset":6,"kind":"mandatory"},{"offset":9,"kind":"mandatory"}]);
        request["blocks"] = json!([title, body]);
        let output = document_body("cut-in-three", &request).expect("three body lines");
        let rows = output["lines"].as_array().expect("rows");
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0]["line"]["range"], json!([0, 12]));
        assert_eq!(rows[1]["line"]["range"], json!([12, 21]));
        assert_eq!(rows[0][cross], first);
        assert_eq!(rows[1][cross], second);
        assert_eq!(rows[0][direction], 4);
        assert_eq!(rows[1][direction], 4);
        for line in &rows[2..5] {
            assert_eq!(line[direction], 48);
            assert_eq!(line["measure"], 80);
        }
        assert_eq!(rows[5]["measure"], 128);
        request["blocks"][0]["text"] = wrap_paragraph(5)["text"].clone();
        let short = document_body("cut-in-two", &request).expect("two body lines");
        assert_eq!(
            json!([
                short["lines"][1]["measure"],
                short["lines"][2]["measure"],
                short["lines"][3]["measure"]
            ]),
            json!([72, 72, 128])
        );
    }
}

#[test]
fn wire_document_shares_cut_in_space_at_the_column_foot_by_request() {
    let mut request = page_request("horizontal-tb", [8, 16, 4, 1], [4, 0]);
    let mut title = wrap_paragraph(7);
    title["id"] = json!("head");
    title["kind"] = json!("cut-in-heading");
    let mut body = wrap_paragraph(2);
    body["text"]["breaks"] = json!([{"offset":3,"kind":"mandatory"}]);
    request["blocks"] = json!([one_cell("one"), one_cell("two"), title, body]);
    let moved = document_body("cut-in-move", &request).expect("next page");
    assert_eq!(moved["lines"][2]["page"], 2);
    request["blocks"][2]["compact_foot"] = json!(true);
    request["blocks"][2]["spacing"] = json!({"indent":0,"line_gap":4});
    let kept = document_body("cut-in-foot", &request).expect("at the foot");
    let rows = kept["lines"].as_array().expect("lines");
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[2]["page"], 1);
    assert_eq!(rows[2]["y"], 24);
    assert_eq!(rows[3]["y"], 36);
    assert_eq!(rows[4]["x"], 40);
    assert_eq!(rows[5]["measure"], 88);
}

#[test]
fn wire_document_excludes_headings_from_body_cluster_references() -> io::Result<()> {
    let picture = "an illustration must reference the start of a body cluster";
    let table = "a table must reference the start of a body cluster";
    let note = "a footnote must reference the start of a body cluster";
    for kind in ["run-in-heading", "cut-in-heading", "heading"] {
        let mut title = one_cell("h");
        title["kind"] = json!(kind);
        if kind == "heading" {
            title["line_span"] = json!(2);
        }
        let mut request = page_request("horizontal-tb", [8, 12, 6, 1], [4, 0]);
        request["blocks"] = json!([title, one_cell("p")]);
        for (p, t, n, id, reason) in [
            ("h", "h", "h", "note", picture),
            ("p", "h", "h", "note", table),
            ("p", "p", "h", "note", note),
            ("h", "h", "h", "h", "duplicate block identifier"),
        ] {
            request["illustrations"] = json!([{"id":"plate","anchor":{"block_id":p,"offset":0},"size":{"inline":8,"block":8}}]);
            request["tables"] =
                json!([{"id":"table","anchor":{"block_id":t,"offset":0},"inline":8,"rows":[8]}]);
            request["notes"] = json!([footnote(id, n, 1)]);
            let invalid = document_message("invalid", "request", &request);
            check_diagnostic("title-reference", &invalid.to_string(), reason)?;
        }
    }
    Ok(())
}

fn spanning_page(mode: &str, columns: i32, front: usize, after: usize) -> Value {
    let mut request = page_request(mode, [8, 4, 8, columns], [0, 8]);
    let mut title = wrap_paragraph(12);
    if let Some(fields) = title.as_object_mut() {
        fields.insert("id".into(), json!("title"));
        fields.insert("kind".into(), json!("heading"));
        fields.insert("line_span".into(), json!(2));
        fields.insert("column_span".into(), json!(3));
    }
    let blocks = (0..front)
        .map(|n| one_cell(&format!("p{n}")))
        .chain([title])
        .chain((0..after).map(|n| one_cell(&format!("a{n}"))))
        .collect::<Vec<_>>();
    if let Some(fields) = request.as_object_mut() {
        fields.insert("blocks".into(), Value::Array(blocks));
    }
    request
}

#[test]
fn wire_document_turns_body_lines_above_full_headings() {
    for (mode, cross, advance) in [("horizontal-tb", "y", "x"), ("vertical-rl", "x", "y")] {
        let request = spanning_page(mode, 3, 7, 10);
        let out = document_body("column-span", &request).expect("full heading");
        let rows = out["lines"].as_array().expect("lines");
        let ids = rows
            .iter()
            .map(|r| r["block_id"].as_str().expect("block"))
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            [
                "p0", "p1", "p2", "title", "a0", "a1", "a2", "p3", "p4", "p5", "a3", "a4", "a5",
                "p6", "a6", "a7", "a8", "a9"
            ]
        );
        assert_eq!(rows[3]["measure"], 112);
        assert_eq!(rows[3]["line"]["range"], json!([0, 36]));
        assert_eq!(rows[3][advance], 0);
        assert_eq!(rows[3][cross], 28);
        let columns = &out["spreads"][0]["pages"][0]["columns"];
        assert_eq!(columns[0]["lines"], json!([0, 7]));
        assert_eq!(columns[1]["lines"], json!([7, 13]));
        assert_eq!(columns[2]["lines"], json!([13, 17]));
        for index in [4, 10, 14] {
            assert_eq!(
                rows[index][cross],
                if mode == "horizontal-tb" { 40 } else { 16 }
            );
        }
        assert_eq!(rows[17]["page"], 2);
    }
}

#[test]
fn wire_document_chooses_the_first_spanned_column_at_the_midpoint() {
    for (mode, cross, advance) in [("horizontal-tb", "y", "x"), ("vertical-rl", "x", "y")] {
        for (front, explicit, start, from, reflected) in [
            (3, None, 0, 12, 44),
            (9, None, 0, 28, 28),
            (12, None, 1, 20, 36),
            (13, None, 1, 20, 36),
            (7, Some(2), 2, 4, 52),
            (12, Some(0), 0, 36, 20),
        ] {
            let mut request = spanning_page(mode, 5, front, 1);
            if let Some(col) = explicit {
                request["blocks"][front]["first_column"] = json!(col);
            }
            let out = document_body("span-column", &request).expect("partial heading");
            let rows = out["lines"].as_array().expect("lines");
            let title = rows
                .iter()
                .find(|r| r["block_id"] == "title")
                .expect("title");
            assert_eq!(title["page"], 1);
            assert_eq!(title["column"], start);
            assert_eq!(title[advance], [0, 40, 80][start]);
            assert_eq!(
                title[cross],
                if mode == "horizontal-tb" {
                    from
                } else {
                    reflected
                }
            );
            let body = rows
                .iter()
                .find(|r| r["block_id"] == "a0")
                .expect("first body line");
            assert_eq!(body["column"], start);
        }
    }
}

#[test]
fn wire_document_distinguishes_bad_span_fields_from_no_space() {
    for (key, value) in [
        ("column_span", json!(1)),
        ("first_column", json!(-1)),
        ("column_span", json!(null)),
        ("first_column", json!("0")),
    ] {
        let mut request = spanning_page("horizontal-tb", 3, 0, 1);
        request["blocks"][0][key] = value;
        check_document_failure("invalid-span", &request, "invalid block").expect("bad value");
    }
    let mut request = spanning_page("horizontal-tb", 3, 0, 1);
    request["blocks"][0]["first_column"] = json!(1);
    let out = document_body("span-outside", &request).expect("unavailable column");
    assert_eq!(
        out,
        json!({"refusal":{"block_id":"title","range":[0,36],"code":"layout.heading-does-not-fit"}})
    );
    request["blocks"][0]
        .as_object_mut()
        .expect("heading")
        .remove("column_span");
    check_document_failure("no-span", &request, "invalid block").expect("missing span");
}

fn two_column_heading(mode: &str) -> Value {
    let mut request = page_request(mode, [8, 4, 6, 2], [0, 8]);
    let mut heading = heading_block(3, false);
    if let Some(fields) = heading.as_object_mut() {
        fields.insert("column_span".into(), json!(2));
    }
    if let Some(fields) = request.as_object_mut() {
        fields.insert("blocks".into(), json!([heading, one_cell("a0")]));
    }
    request
}

#[test]
fn wire_document_resumes_tables_below_spanning_headings() {
    for (mode, positions) in [
        (
            "horizontal-tb",
            [(1, 0, 0, 32), (1, 1, 40, 24), (2, 0, 0, 0)],
        ),
        ("vertical-rl", [(1, 0, 0, 0), (1, 1, 8, 40), (2, 0, 32, 0)]),
    ] {
        let mut request = two_column_heading(mode);
        request["tables"] =
            json!([{"id":"t","anchor":{"block_id":"a0","offset":0},"inline":32,"rows":[16,16,16]}]);
        let out = document_body("table-below-heading", &request).expect("split table");
        let lines = out["lines"].as_array().expect("lines");
        assert_eq!(lines.len(), 5, "{out}");
        for ((row, (page, column, x, y)), range) in
            lines[2..]
                .iter()
                .zip(positions)
                .zip([[0, 1], [1, 2], [2, 3]])
        {
            assert_eq!(row["page"], page);
            assert_eq!(row["column"], column);
            assert_eq!(row["x"], x);
            assert_eq!(row["y"], y);
            assert_eq!(row["table"]["rows"], json!(range));
        }
        assert_eq!(lines[3]["table"]["previous"], json!([1, 0]));
        assert_eq!(lines[3]["table"]["next"], json!([2, 0]));
    }
}

#[test]
fn wire_document_links_table_fragments_across_a_reserved_column() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        let mut request = two_column_heading(mode);
        request["tables"] =
            json!([{"id":"t","anchor":{"block_id":"a0","offset":0},"inline":32,"rows":[16,32]}]);
        let out = document_body("table-beyond-heading", &request).expect("split table");
        let lines = out["lines"].as_array().expect("lines");
        assert_eq!(lines.len(), 4, "{out}");
        assert_eq!(lines[2]["table"]["next"], json!([2, 0]));
        assert_eq!(lines[3]["page"], 2);
        assert_eq!(lines[3]["column"], 0);
        assert_eq!(lines[3]["table"]["previous"], json!([1, 0]));
        assert_eq!(lines[3]["table"]["rows"], json!([1, 2]));
    }
}

#[test]
fn wire_document_reserves_the_heading_and_rule_before_continuing_a_note() {
    let mut request = two_column_heading("horizontal-tb");
    request["notes"] = json!([footnote("n", "a0", 5)]);
    let out = document_body("note-below-heading", &request).expect("split note");
    let lines = out["lines"].as_array().expect("lines");
    let rows = lines
        .iter()
        .skip(2)
        .map(|r| json!([r["page"], r["column"], r["y"], r["footnote"]["rule"]["y"]]))
        .collect::<Vec<_>>();
    assert_eq!(
        Value::Array(rows),
        json!([
            [1, 0, 42, 37],
            [1, 1, 33, 28],
            [1, 1, 42, null],
            [2, 0, 33, 28],
            [2, 0, 42, null]
        ])
    );
    assert_eq!(lines[4]["footnote"]["next"], json!([2, 0]));
    assert_eq!(lines[5]["footnote"]["previous"], json!([1, 1]));
}

#[test]
fn wire_document_keeps_deep_note_links_across_a_reserved_column() {
    let mut request = two_column_heading("horizontal-tb");
    request["notes"] = json!([footnote("n", "a0", 2)]);
    request["notes"][0]["text"]["clusters"][1]["size"] = json!({"inline":6,"block":16});
    let out = document_body("note-beyond-heading", &request).expect("split note");
    let lines = out["lines"].as_array().expect("lines");
    assert_eq!(lines.len(), 4, "{out}");
    assert_eq!(lines[2]["footnote"]["next"], json!([2, 0]));
    assert_eq!(lines[3]["page"], 2);
    assert_eq!(lines[3]["column"], 0);
    assert_eq!(lines[3]["footnote"]["rule"]["y"], 22);
    assert_eq!(lines[3]["footnote"]["previous"], json!([1, 0]));
}

#[test]
fn wire_lines_keep_the_paragraph_depth_under_smaller_clusters() {
    for (mode, middle, end) in [("horizontal-tb", 8, 20), ("vertical-rl", -8, -20)] {
        let sizes = [6, 12, 7];
        let clusters = sizes
            .into_iter()
            .zip([[0, 3], [3, 6], [6, 9]])
            .map(|(n, range)| json!({"range":range,"advance":n,"size":{"inline":n,"block":n}}))
            .collect::<Vec<_>>();
        let request = json!({
            "source":"日月火","size":{"inline":8,"block":8},"frame":"full-em","clusters":clusters,
            "breaks":[{"offset":3,"kind":"mandatory"},{"offset":6,"kind":"mandatory"}],
            "line_extent":24,"writing_mode":mode
        });
        let out = wire_layout("paragraph-depth", &request).expect("mixed sizes");
        let rows = out["lines"].as_array().expect("composed lines");
        let depths = rows
            .iter()
            .map(|r| {
                json!([
                    r["block_origin"],
                    r["block_extent"],
                    r["clusters"][0]["size"]["block"]
                ])
            })
            .collect::<Vec<_>>();
        assert_eq!(
            Value::Array(depths),
            json!([[0, 8, 6], [middle, 12, 12], [end, 8, 7]])
        );
    }
}

#[test]
fn wire_document_keeps_the_note_depth_under_smaller_marked_text() {
    let mut request = two_column_heading("horizontal-tb");
    request["notes"] = json!([footnote("n", "a0", 2)]);
    for index in [0, 1] {
        request["notes"][0]["text"]["clusters"][index]["size"] = json!({"inline":6,"block":2});
    }
    let out = document_body("smaller-note-text", &request).expect("note");
    let lines = out["lines"].as_array().expect("lines");
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[2]["line"]["block_extent"], 6);
    assert_eq!(lines[2]["footnote"]["rule"]["y"], 37);
    assert_eq!(lines[2]["footnote"]["next"], json!([1, 1]));
    assert_eq!(lines[3]["footnote"]["previous"], json!([1, 0]));
}

#[test]
fn wire_document_reserves_the_picture_below_the_spanning_heading() {
    for (mode, x, y) in [("horizontal-tb", 40, 24), ("vertical-rl", 0, 40)] {
        let mut request = two_column_heading(mode);
        request["illustrations"] = json!([{"id":"pic","anchor":{"block_id":"a0","offset":0},"size":{"inline":32,"block":24}}]);
        let out = document_body("reserved-picture", &request).expect("picture below heading");
        let lines = out["lines"].as_array().expect("lines");
        assert_eq!(lines.len(), 3);
        let pic = &lines[2];
        assert_eq!(pic["illustration"]["placement"], "next-column");
        assert_eq!(pic["page"], 1);
        assert_eq!(pic["column"], 1);
        assert_eq!((pic["x"].clone(), pic["y"].clone()), (json!(x), json!(y)));
    }
}

#[test]
fn wire_document_fills_free_lines_before_a_deferred_picture() {
    for (mode, x, axis, start) in [("horizontal-tb", 0, "y", 32), ("vertical-rl", 23, "x", 8)] {
        let mut request = two_column_heading(mode);
        request["blocks"]
            .as_array_mut()
            .expect("blocks")
            .extend((1..=6).map(|n| one_cell(&format!("a{n}"))));
        request["illustrations"] = json!([{"id":"pic","anchor":{"block_id":"a0","offset":0},"size":{"inline":32,"block":25}}]);
        let out = document_body("deferred-picture", &request).expect("deferred picture");
        let lines = out["lines"].as_array().expect("lines");
        assert_eq!(lines.len(), 9, "{out}");
        for (row, id) in lines[1..7].iter().zip(0..6) {
            assert_eq!(row["block_id"], format!("a{id}"));
            assert_eq!(row["page"], 1);
            assert_eq!(row["column"], id / 3);
        }
        let pic = &lines[7];
        assert_eq!(pic["illustration"]["placement"], "next-column");
        assert_eq!(pic["page"], 2);
        assert_eq!(pic["column"], 0);
        assert_eq!(json!([pic["x"], pic["y"]]), json!([x, 0]));
        assert_eq!(
            json!([lines[8]["page"], lines[8]["column"], lines[8][axis]]),
            json!([2, 0, start])
        );
    }
}

#[test]
fn wire_document_shifts_the_reference_below_the_spanning_heading() {
    for (mode, x, y, offsets) in [
        ("horizontal-tb", 0, 36, [24, 32, 40]),
        ("vertical-rl", 0, 0, [16, 8, 0]),
    ] {
        let mut request = two_column_heading(mode);
        request["blocks"]
            .as_array_mut()
            .expect("blocks")
            .extend((1..=3).map(|n| one_cell(&format!("a{n}"))));
        request["illustrations"] = json!([{"id":"pic","anchor":{"block_id":"a1","offset":0},"size":{"inline":32,"block":12}}]);
        let out = document_body("shift-reference", &request).expect("picture at the foot");
        let lines = out["lines"].as_array().expect("lines");
        assert_eq!(lines.len(), 6, "{out}");
        let pic = &lines[2];
        assert_eq!(pic["illustration"]["placement"], "column-foot");
        assert_eq!(
            json!([pic["page"], pic["column"], pic["x"], pic["y"]]),
            json!([1, 0, x, y])
        );
        let axis = if mode == "horizontal-tb" { "y" } else { "x" };
        for ((row, id), at) in lines[3..].iter().zip(1..=3).zip(offsets) {
            assert_eq!(row["block_id"], format!("a{id}"));
            assert_eq!(
                json!([row["page"], row["column"], row[axis]]),
                json!([1, 1, at])
            );
        }
    }
}

#[test]
fn wire_document_keeps_ordinary_headings_below_a_spanning_heading() {
    for (mode, axis, head, body) in [("horizontal-tb", "y", 28, 40), ("vertical-rl", "x", 12, 0)] {
        for n in 1..=3 {
            let mut request = two_column_heading(mode);
            let blocks = request["blocks"].as_array_mut().expect("blocks");
            blocks.extend((1..n).map(|i| one_cell(&format!("a{i}"))));
            let mut title = heading_block(2, false);
            title["id"] = json!("small");
            blocks.extend([title, one_cell("following")]);
            let out =
                document_body("heading-below-heading", &request).expect("heading in second column");
            let lines = out["lines"].as_array().expect("lines");
            assert_eq!(lines.len(), n + 3);
            for (row, at) in lines[n + 1..].iter().zip([head, body]) {
                assert_eq!(
                    json!([row["page"], row["column"], row[axis]]),
                    json!([1, 1, at])
                );
            }
        }
    }
}

#[test]
fn wire_document_skips_reserved_column_tops_for_a_heading() {
    for (policy, slots, y) in [("auto", 3, 8), ("column", 2, 4)] {
        let mut request = two_column_heading("horizontal-tb");
        request["page"]["columns"] = json!(4);
        request["blocks"][0]["column_span"] = json!(3);
        let mut title = heading_block(slots, false);
        title["id"] = json!("small");
        title["break_before"] = json!(policy);
        request["blocks"]
            .as_array_mut()
            .expect("blocks")
            .extend([title, one_cell("following")]);
        let out = document_body("column-after-heading", &request).expect("first empty column");
        let lines = out["lines"].as_array().expect("lines");
        assert_eq!(lines.len(), 4);
        for (row, at) in lines[2..].iter().zip([y, 8 * slots]) {
            assert_eq!(
                json!([row["page"], row["column"], row["y"]]),
                json!([1, 3, at])
            );
        }
    }
}

#[test]
fn wire_document_excludes_booked_pictures_from_spanning_headings() {
    for (depth, slots, boundary, page, at) in [
        (24, 1, "auto", 2, 0),
        (25, 1, "auto", 1, 32),
        (25, 2, "auto", 3, 4),
        (25, 1, "page", 3, 0),
        (25, 1, "verso", 4, 0),
        (48, 2, "auto", 3, 4),
    ] {
        let mut request = two_column_heading("horizontal-tb");
        let mut next = heading_block(slots, false);
        next["id"] = json!("next-heading");
        next["column_span"] = json!(2);
        next["break_before"] = json!(boundary);
        request["blocks"]
            .as_array_mut()
            .expect("blocks")
            .extend([next, one_cell("body")]);
        request["illustrations"] = json!([{"id":"pic","anchor":{"block_id":"a0","offset":0},"size":{"inline":32,"block":depth}}]);
        let out = document_body("picture-before-span", &request).expect("keep both reservations");
        let lines = out["lines"].as_array().expect("lines");
        assert_eq!(lines.len(), 5);
        let title = lines
            .iter()
            .find(|row| row["block_id"] == "next-heading")
            .expect("title");
        assert_eq!(
            json!([title["page"], title["column"], title["y"]]),
            json!([page, 0, at]),
            "{boundary} {depth} {slots}"
        );
        let pic = lines
            .iter()
            .find(|row| row["block_id"] == "pic")
            .expect("picture");
        let position = if depth == 24 { [1, 1, 24] } else { [2, 0, 0] };
        assert_eq!(
            json!([pic["page"], pic["column"], pic["y"]]),
            json!(position)
        );
    }
}

fn bottom_labels(width: i32) -> Value {
    let head = json!({"text":"日","size":{"inline":width,"block":6}});
    json!({"page_number":{"inline":8,"block":6},"head_position":"bottom-outer",
           "odd_head":head,"even_head":head})
}

fn labeled_picture(mode: &str, depth: i32) -> Value {
    let mut request = two_column_heading(mode);
    if let Some(page) = request.get_mut("page").and_then(Value::as_object_mut) {
        page.insert("labels".into(), bottom_labels(8));
        if mode == "horizontal-tb" {
            page.insert("columns".into(), json!(1));
            page.insert("column_gap".into(), json!(0));
        }
    }
    if let Some(fields) = request.as_object_mut() {
        if mode == "horizontal-tb" {
            fields.insert("blocks".into(), json!([one_cell("a0")]));
        }
        fields.insert("illustrations".into(),json!([{"id":"pic","anchor":{"block_id":"a0","offset":0},"size":{"inline":32,"block":depth}}]));
    }
    request
}

#[test]
fn wire_document_hides_only_numbers_next_to_the_illustration() {
    for (mode, depth, show, x) in [
        ("horizontal-tb", 39, true, 4),
        ("horizontal-tb", 40, false, 24),
        ("vertical-rl", 24, false, 8),
    ] {
        let request = labeled_picture(mode, depth);
        let out = document_body("picture-number", &request).expect("measured illustration");
        let leaf = &out["spreads"][0]["pages"][0];
        assert_eq!(leaf.get("page_number").is_some(), show);
        assert_eq!(leaf["running_head"]["x"], x);
    }
}

#[test]
fn wire_document_hides_numbers_for_each_adjacent_table_fragment() {
    let mut request = page_request("horizontal-tb", [8, 4, 6, 1], [0, 0]);
    request["page"]["labels"] = bottom_labels(8);
    request["blocks"] = json!([one_cell("a0")]);
    request["tables"] =
        json!([{"id":"table","anchor":{"block_id":"a0","offset":0},"inline":32,"rows":[40,48,39]}]);
    let out = document_body("table-numbers", &request).expect("three pages");
    for (spread, page, x) in [(0, 0, 24), (1, 0, 0)] {
        let leaf = &out["spreads"][spread]["pages"][page];
        assert!(leaf.get("page_number").is_none());
        assert_eq!(leaf["running_head"]["x"], x);
    }
    let last = &out["spreads"][1]["pages"][1];
    assert_eq!(last["page_number"]["text"], "3");
    assert_eq!(last["running_head"]["x"], 4);
}

#[test]
fn wire_document_hides_the_number_before_sizing_the_pair() {
    let mut request = labeled_picture("horizontal-tb", 40);
    request["page"]["labels"] = bottom_labels(32);
    let out = document_body("long-head", &request).expect("full-width running head");
    let leaf = &out["spreads"][0]["pages"][0];
    assert_eq!(leaf["running_head"]["x"], 0);
    assert!(leaf.get("page_number").is_none());
}

#[test]
fn wire_document_applies_number_clearance_before_spacing_heads() {
    for (mode, depth, shift) in [("horizontal-tb", 40, 4), ("vertical-rl", 24, 28)] {
        let mut request = labeled_picture(mode, depth);
        for (clearance, show) in [("overlap", true), ("adjacent", false)] {
            request["page"]["labels"]["number_clearance"] = json!(clearance);
            let out = document_body("clearance", &request).expect("number clearance");
            let page = &out["spreads"][0]["pages"][0];
            assert_eq!(page.get("page_number").is_some(), show);
            if show {
                assert_eq!(page["running_head"]["x"], shift);
            }
        }
        for bad in [json!("off"), json!(true), Value::Null] {
            request["page"]["labels"]["number_clearance"] = bad;
            check_document_failure("bad-clearance", &request, "invalid page labels")
                .expect("invalid choice");
        }
    }
}

#[test]
fn wire_document_applies_label_exceptions_to_physical_pages() {
    let mut request = page_request("horizontal-tb", [8, 4, 1, 1], [0, 0]);
    let mut labels = bottom_labels(8);
    labels["head_position"] = json!("top-outer");
    labels["number_position"] = json!("top-outer");
    labels["omit_heads_on"] = json!([4, 1]);
    labels["omit_numbers_on"] = json!([2, 4]);
    labels["bottom_center_numbers_on"] = json!([3, 4]);
    request["page"]["labels"] = labels;
    request["blocks"] = json!([
        one_cell("a"),
        one_cell("b"),
        one_cell("c"),
        one_cell("d"),
        one_cell("e")
    ]);
    let out = document_body("exception-pages", &request).expect("five printed pages");
    let first = &out["spreads"][0]["pages"][0];
    assert!(first.get("running_head").is_none());
    assert_eq!(first["page_number"]["text"], "1");
    let pair = &out["spreads"][1]["pages"];
    assert!(pair[0].get("page_number").is_none());
    assert_eq!(pair[0]["running_head"]["x"], 0);
    assert_eq!(pair[1]["running_head"]["x"], 24);
    assert_eq!(pair[1]["page_number"]["text"], "3");
    assert_eq!(pair[1]["page_number"]["x"], 12);
    assert_eq!(pair[1]["page_number"]["y"], 20);
    let last = &out["spreads"][2]["pages"];
    assert!(last[0].get("page_number").is_none());
    assert!(last[0].get("running_head").is_none());
    assert_eq!(last[1]["page_number"]["text"], "5");
    assert_eq!(last[1]["running_head"]["x"], 4);
}

#[test]
fn wire_document_keeps_label_exceptions_across_a_blank_leaf() {
    let mut request = page_request("horizontal-tb", [8, 6, 3, 1], [2, 4]);
    let mut labels = bottom_labels(8);
    labels["omit_heads_on"] = json!([1, 3, 99]);
    labels["omit_numbers_on"] = json!([2]);
    labels["bottom_center_numbers_on"] = json!([]);
    request["page"]["labels"] = labels;
    let mut title = heading_block(2, false);
    title["break_before"] = json!("verso");
    request["blocks"] = json!([title, one_cell("p"), one_cell("q")]);
    let out = document_body("blank-exceptions", &request).expect("blank recto");
    assert_eq!(out["spreads"][0]["pages"][0]["columns"], json!([]));
    let pair = &out["spreads"][1]["pages"];
    assert!(pair[0].get("page_number").is_none());
    assert_eq!(pair[0]["running_head"]["text"], "日");
    assert_eq!(pair[1]["page_number"]["text"], "3");
    assert!(pair[1].get("running_head").is_none());
}

#[test]
fn wire_document_checks_label_exception_lists_before_composition() {
    let mut request = page_request("horizontal-tb", [8, 4, 2, 1], [0, 0]);
    request["blocks"] = json!([one_cell("p")]);
    for key in [
        "omit_heads_on",
        "omit_numbers_on",
        "bottom_center_numbers_on",
    ] {
        for bad in [
            json!([0]),
            json!([-1]),
            json!([1, 2, 1]),
            json!([2_147_483_648_i64]),
            json!(["1"]),
            json!(1),
            Value::Null,
        ] {
            let mut labels = bottom_labels(8);
            labels[key] = bad;
            request["page"]["labels"] = labels;
            check_document_failure("bad-exceptions", &request, "invalid page labels")
                .expect("bad page list");
        }
    }
}

#[test]
fn wire_document_requires_four_ascii_hex_digits_after_each_unicode_escape() -> io::Result<()> {
    for escape in [
        r"\u+041",
        r"\u-000",
        r"\u#x41",
        r"\u#b11",
        r"\u#e41",
        r"\u2/01",
        r"\u1+0i",
        r"\u1@00",
        r"\u００４１",
        r"\uD800\u+DC0",
    ] {
        let message = empty_request(escape.as_bytes());
        let line = utf8(&message);
        check_record_failure("hex-escape", line.trim_end(), "invalid JSON")?;
    }
    for line in [r#"{"a":1,"a":2,"\u+041":0}"#, r#"{"\u#x41":1.0}"#] {
        check_record_failure("hex-key", line, "invalid JSON")?;
    }
    let message = empty_request(br"\u0041\u00Af\uD83d\udE00\uFFFF");
    let output = document_exchange("hex-case", &message)?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(io::Error::other(format!(
            "valid escape refused: {output:?}"
        )));
    }
    let response = parse_json(&utf8(&output.stdout)).map_err(io::Error::other)?;
    if response.get("id") != Some(&json!("A\u{af}😀\u{ffff}")) {
        return Err(io::Error::other(format!(
            "wrong decoded identifier: {response}"
        )));
    }
    Ok(())
}

fn page_mark(mode: &str, start: usize, end: usize, count: usize) -> Value {
    let mut request = page_request(mode, [8, 5, 4, 1], [4, 0]);
    let mut block = wrap_paragraph(3);
    let source = "※".repeat(count);
    let starts = source.char_indices().map(|(i, _)| i);
    let clusters = starts
        .clone()
        .zip(starts.skip(1).chain([source.len()]))
        .map(|(a, b)| json!({"range":[a,b],"advance":3}))
        .collect::<Vec<_>>();
    let annotation = json!({"source":source,"size":{"inline":3,"block":3},"frame":"full-em","clusters":clusters});
    if let Some(text) = block.get_mut("text").and_then(Value::as_object_mut) {
        text.insert("breaks".into(), json!([]));
        text.insert(
            "constructs".into(),
            json!([{"kind":"reference-mark","range":[start,end],"annotation":annotation}]),
        );
    }
    if let Some(fields) = request.as_object_mut() {
        fields.insert("blocks".into(), json!([block]));
    }
    request
}

#[test]
fn wire_document_aligns_interlinear_marks_inside_the_line() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (range, count, alignment, indent, origin) in [
            (0..6, 1, "justify", 0, 13),
            (3..6, 3, "start", 0, 7),
            (0..3, 4, "start", 0, 0),
            (0..3, 4, "start", 6, 2),
            (0..3, 4, "center", 0, 4),
            (0..3, 4, "end", 0, 12),
        ] {
            let mut request = page_mark(mode, range.start, range.end, count);
            request["blocks"][0]["text"]["alignment"] = json!(alignment);
            request["blocks"][0]["text"]["first_line_indent"] = json!(indent);
            let body = document_body("page-mark", &request).expect("aligned page mark");
            let marks = &body["lines"][0]["line"]["attachments"];
            for i in 0..count {
                assert_eq!(
                    marks[i]["inline"],
                    json!(origin + 3 * i),
                    "{mode} {range:?} {alignment} {indent}"
                );
            }
        }
    }
}

#[test]
fn wire_document_counts_only_ruby_overhang_in_tabbed_line_widths() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (stop, width) in [("start", 32), ("center", 28), ("end", 24)] {
            for (kind, pages, first) in [
                ("reference-mark", true, 28),
                ("reference-mark", false, 30),
                ("script", true, 30),
                ("script", false, 30),
            ] {
                let mut request = page_mark(mode, 4, 7, 4);
                if !pages {
                    request.as_object_mut().expect("document").remove("page");
                    request["line_extent"] = json!(40);
                }
                let text = &mut request["blocks"][0]["text"];
                text["source"] = json!("日\t日");
                text["clusters"] = json!([
                    {"range":[0,3],"advance":8},{"range":[3,4],"advance":1},{"range":[4,7],"advance":8}
                ]);
                text["constructs"][0]["kind"] = json!(kind);
                text["tab_stops"] = json!([{"position":24,"alignment":stop}]);
                text["alignment"] = json!("end");
                let body = document_body("tabbed-mark", &request).expect("tab and mark");
                let line = &body["lines"][0]["line"];
                assert_eq!(
                    line["inline_extent"],
                    json!(width),
                    "{mode} {kind} {stop} {pages}"
                );
                assert_eq!(line["inline_origin"], json!(40 - width));
                assert_eq!(line["attachments"][0]["inline"], json!(first));
            }
        }
    }
}

#[test]
fn wire_document_interlinear_marks_preserve_the_body_cells() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (kind, before) in [
            ("reference-mark", 3),
            ("ruby", 3),
            ("emphasis-dots", 4),
            ("script", 3),
            ("mixed", 4),
        ] {
            let mut request = page_mark(mode, 0, 3, 1);
            let text = &mut request["blocks"][0]["text"];
            let mut mark = text["constructs"][0].clone();
            let dots = json!({"kind":"emphasis-dots","range":[3,6],"mark":"・"});
            text["constructs"] = match kind {
                "mixed" => {
                    mark["kind"] = json!("script");
                    json!([mark, dots])
                },
                "emphasis-dots" => json!([dots]),
                "ruby" => {
                    mark["kind"] = json!("ruby");
                    mark["ruby_kind"] = json!("group");
                    mark["runs"] = json!([{"base":[0,3],"annotation":[0,3]}]);
                    json!([mark])
                },
                _ => {
                    mark["kind"] = json!(kind);
                    json!([mark])
                },
            };
            request["blocks"]
                .as_array_mut()
                .expect("blocks")
                .push(one_cell("after"));
            let body = document_body("between-cells", &request).expect("interlinear marks");
            let lines = &body["lines"];
            let following = if mode == "horizontal-tb" {
                &lines[1]["y"]
            } else {
                &lines[1]["x"]
            };
            let position = if mode == "horizontal-tb" { 12 } else { 24 };
            assert_eq!(following, &json!(position), "{mode} {kind}");
            assert_eq!(
                lines[0]["line"]["block_extent"],
                8 + before,
                "{mode} {kind}"
            );
            assert_eq!(lines[0]["interlinear_before"], before, "{mode} {kind}");
            assert!(lines[1].get("interlinear_before").is_none());
        }
    }
}

#[test]
fn wire_document_interlinear_marks_remain_visible_on_headings() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for kind in ["heading", "run-in-heading", "cut-in-heading"] {
            let mut request = page_mark(mode, 0, 3, 1);
            request["page"]["characters_per_line"] = json!(9);
            request["blocks"][0]["kind"] = json!(kind);
            if kind == "heading" {
                request["blocks"][0]["line_span"] = json!(1);
            }
            request["blocks"]
                .as_array_mut()
                .expect("paragraphs")
                .push(one_cell("after"));
            let body = document_body("marks-on-headings", &request).expect("heading");
            let first = &body["lines"][0];
            assert_eq!(first["page"], 1, "{mode} {kind}");
            assert_eq!(first["interlinear_before"], 3, "{mode} {kind}");
            if kind != "cut-in-heading" {
                let edge = if mode == "horizontal-tb" {
                    json!(0)
                } else {
                    json!(36)
                };
                assert_eq!(
                    first[if mode == "horizontal-tb" { "y" } else { "x" }],
                    edge,
                    "{mode} {kind}"
                );
            }
        }
    }
}

#[test]
fn wire_document_distributes_a_shorter_reading_on_one_group_base() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        for (distribution, remainder, expected) in [
            ("jis", "leading", 3),
            ("jis", "trailing", 2),
            ("flush", "leading", 0),
            ("flush", "trailing", 0),
        ] {
            let mut request = page_mark(mode, 0, 3, 1);
            let text = &mut request["blocks"][0]["text"];
            let ruby = &mut text["constructs"][0];
            ruby["kind"] = json!("ruby");
            ruby["ruby_kind"] = json!("group");
            ruby["runs"] = json!([{"base":[0,3],"annotation":[0,3]}]);
            text["style"] =
                json!({"ruby.group_distribution":distribution,"adjustment.remainder":remainder});
            let body = document_body("single-group", &request).expect("single group base");
            assert_eq!(
                body["lines"][0]["line"]["attachments"][0]["inline"],
                json!(expected),
                "{mode} {distribution} {remainder}"
            );
        }
    }
}

fn endnote(count: usize) -> Value {
    measured_note("n", "p", count, ("endnote", 7))
}

#[test]
fn wire_document_endnote_moves_surplus_to_the_top_at_the_column_foot() {
    for (mode, cross, along) in [("horizontal-tb", "y", "x"), ("vertical-rl", "x", "y")] {
        for (lines, start) in [(4, 17), (3, 25)] {
            let mut request = page_request(mode, [9, 43, lines, 1], [8, 0]);
            request["blocks"] = json!([one_cell("p"), endnote(2), one_cell("q")]);
            let body = document_body("note-at-edge", &request).expect("endnote");
            let rows = body["lines"].as_array().expect("body and note");
            assert_eq!(rows.len(), 4);
            assert!(
                !rows[0]
                    .as_object()
                    .expect("first body")
                    .contains_key("endnote")
            );
            for (row, before, inset) in [(&rows[1], start, 16), (&rows[2], start + 11, 30)] {
                let position = if mode == "horizontal-tb" {
                    before
                } else {
                    lines * 17 - 8 - before - 7
                };
                assert_eq!(row["block_id"], "n");
                assert_eq!(row["page"], 1);
                assert_eq!(row[cross], position);
                assert_eq!(row[along], inset);
                assert_eq!(row["measure"], 387 - inset);
                assert_eq!(
                    row["endnote"],
                    json!({"anchor":{"block_id":"p","offset":0},"previous":null,"next":null})
                );
            }
            assert_eq!(rows[3]["page"], if lines == 3 { 2 } else { 1 });
        }
    }
}

#[test]
fn wire_document_endnote_continues_across_columns_and_pages() {
    for (columns, page, column) in [(1, 2, 0), (2, 1, 1)] {
        let mut request = page_request("horizontal-tb", [9, 43, 2, columns], [8, 0]);
        request["blocks"] = json!([one_cell("p"), endnote(5)]);
        let body = document_body("note-split", &request).expect("split endnote");
        let rows = body["lines"].as_array().expect("body and split note");
        assert_eq!(rows.len(), 6);
        let third = if columns == 1 { 3 } else { 2 };
        let points = rows
            .iter()
            .skip(1)
            .map(|row| json!([row["page"], row["column"], row["x"], row["y"]]))
            .collect::<Vec<_>>();
        let x = column * 387 + 30;
        assert_eq!(
            Value::Array(points),
            json!([
                [1, 0, 16, 19],
                [page, column, x, 8],
                [page, column, x, 19],
                [third, 0, 30, 8],
                [third, 0, 30, 19]
            ])
        );
        assert_eq!(rows[1]["endnote"]["next"], json!([page, column]));
        assert_eq!(rows[2]["endnote"]["previous"], json!([1, 0]));
        assert_eq!(rows[3]["endnote"]["next"], json!([third, 0]));
        assert_eq!(rows[4]["endnote"]["previous"], json!([page, column]));
        assert_eq!(rows[5]["line"]["range"], json!([12, 15]));
    }
}
#[test]
fn wire_document_endnote_accepts_an_alternate_measure_indent_and_gap() {
    let mut request = page_request("horizontal-tb", [9, 43, 4, 1], [8, 0]);
    let mut note = endnote(2);
    note["first_line_characters"] = json!(52);
    note["continuation_indent"] = json!(1);
    note["line_gap"] = json!(3);
    request["blocks"] = json!([one_cell("p"), note]);
    let body = document_body("note-options", &request).expect("endnote format");
    let rows = body["lines"].as_array().expect("body and note");
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1]["x"], 23);
    assert_eq!(rows[1]["measure"], 364);
    assert_eq!(rows[2]["x"], 30);
    assert_eq!(rows[2]["measure"], 357);
    assert_eq!(rows[2]["y"], 27);
}

#[test]
fn wire_document_endnote_references_an_earlier_body_cluster() {
    let reason = "an endnote must reference the start of an earlier body cluster";
    for (target, offset) in [("p", 1), ("q", 0), ("n", 0), ("missing", 0), ("title", 0)] {
        let mut request = page_request("vertical-rl", [9, 43, 4, 1], [8, 0]);
        let mut title = one_cell("title");
        title["kind"] = json!("heading");
        title["line_span"] = json!(1);
        let mut note = endnote(1);
        note["anchor"] = json!({"block_id":target,"offset":offset});
        request["blocks"] = json!([one_cell("p"), title, note, one_cell("q")]);
        let line = document_message("endnote", "request", &request);
        check_diagnostic("endnote", &line.to_string(), reason).expect("endnote reference");
    }
}

#[test]
fn wire_document_endnote_rejects_bad_formats_before_resolving_the_anchor() -> io::Result<()> {
    let mut request = page_request("vertical-rl", [9, 43, 4, 1], [8, 0]);
    for (field, value) in [
        ("continuation_indent", json!(0)),
        ("continuation_indent", json!(3)),
        ("first_line_characters", json!(0)),
        ("first_line_characters", json!(2_147_483_648_i64)),
        ("line_gap", json!(-1)),
        ("line_gap", json!(false)),
        ("line_span", json!(1)),
        ("anchor", json!({"block_id":"p","offset":0,"page":1})),
        ("anchor", json!({"block_id":"","offset":0})),
        ("anchor", json!({"block_id":"p","offset":-1})),
    ] {
        let mut note = endnote(1);
        note[field] = value;
        request["blocks"] = json!([note]);
        check_document_failure("bad-endnote", &request, "invalid endnote")?;
    }
    let flow = json!({"writing_mode":"horizontal-tb","line_extent":120,"blocks":[one_cell("p"),endnote(1)]});
    check_document_failure("no-endnote-grid", &flow, "an endnote needs a page grid")?;
    Ok(())
}

#[test]
fn wire_document_endnote_validator_checks_the_anchor_and_both_continuations() {
    let mut request = page_request("horizontal-tb", [9, 43, 2, 1], [8, 0]);
    request["blocks"] = json!([one_cell("p"), endnote(3)]);
    let body = document_body("endnote-validator", &request).expect("split note");
    let valid = document_message("endnote-validator", "response", &body);
    for (path, replacement) in [
        ("", Value::Null),
        ("/response/lines/1/endnote/next", Value::Null),
        ("/response/lines/2/endnote/previous", Value::Null),
        ("/response/lines/1/endnote/anchor/offset", json!(1)),
        ("/response/lines/3/endnote/anchor/block_id", json!("n")),
        ("/response/lines/3/endnote/next", json!([3, 0])),
        ("/response/lines/3/line/range/0", json!(3)),
        ("/response/lines/1/measure", json!(0)),
    ] {
        let mut message = valid.clone();
        let status = if path.is_empty() {
            0
        } else {
            *message.pointer_mut(path).expect("field") = replacement;
            2
        };
        let mut command = conformance();
        command.arg("validate");
        let answer = output_with_stdin(command, "endnote-links", format!("{message}\n").as_bytes())
            .expect("validate");
        assert_eq!(
            answer.status.code(),
            Some(status),
            "{path} {}",
            utf8(&answer.stderr)
        );
    }
}

#[test]
fn wire_document_endnote_refuses_a_measure_wider_than_the_column_and_continues() {
    let empty = page_request("horizontal-tb", [8, 4, 1, 1], [4, 0]);
    let mut request = empty.clone();
    let mut note = endnote(1);
    note["first_line_characters"] = json!(5);
    request["blocks"] = json!([one_cell("p"), note]);
    let refused = document_message("overflow", "request", &request);
    let kept = document_message("after", "request", &empty);
    let output = document_exchange(
        "endnote-overflow",
        format!("{refused}\n{kept}\n").as_bytes(),
    )
    .expect("compare refusals");
    let refusal =
        json!({"refusal":{"block_id":"n","code":"layout.line-does-not-fit","range":[0,3]}});
    let answer = json!({"grid":{"width":32,"height":8,"line_extent":32},"spreads":[],"lines":[],"diagnostics":[]});
    let before = document_message("overflow", "response", &refusal);
    let after = document_message("after", "response", &answer);
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert_eq!(utf8(&output.stdout), format!("{before}\n{after}\n"));
    let mut check = conformance();
    check.arg("validate");
    let validated =
        output_with_stdin(check, "endnote-overflow", &output.stdout).expect("validate refusal");
    assert!(validated.status.success(), "{}", utf8(&validated.stderr));
}

#[test]
fn wire_document_sidenote_carries_split_lines_ahead_of_local_notes() {
    let mut request = page_request("vertical-rl", [8, 4, 3, 1], [0, 0]);
    request["blocks"] = json!([one_cell("a"), one_cell("b")]);
    request["notes"] = json!([
        measured_note("local", "b", 1, ("sidenote", 6)),
        measured_note("long", "a", 4, ("sidenote", 6))
    ]);
    let body = document_body("side-spreads", &request).expect("three spreads");
    let rows = body["lines"].as_array().expect("body and notes");
    let positions = rows
        .iter()
        .map(|r| json!([r["block_id"], r["page"], r["column"], r["x"], r["y"]]))
        .collect::<Vec<_>>();
    assert_eq!(
        Value::Array(positions),
        json!([
            ["a", 1, 0, 16, 0],
            ["long", 1, 0, 0, 2],
            ["b", 2, 0, 16, 0],
            ["long", 3, 0, 9, 2],
            ["long", 3, 0, 0, 2],
            ["long", 5, 0, 9, 2],
            ["local", 5, 0, 0, 2]
        ])
    );
    assert_eq!(rows[1]["sidenote"]["next"], json!([3, 0]));
    assert_eq!(rows[3]["sidenote"]["previous"], json!([1, 0]));
    assert_eq!(rows[4]["sidenote"]["next"], json!([5, 0]));
    assert_eq!(rows[5]["sidenote"]["previous"], json!([3, 0]));
    assert_eq!(rows[6]["sidenote"]["previous"], Value::Null);
    assert_eq!(
        rows[6]["sidenote"]["anchor"],
        json!({"block_id":"b","offset":0})
    );
    assert_eq!(
        rows[1]["sidenote"]["rule"],
        json!({"x":10,"y":0,"length":10,"thickness":1})
    );
    assert_eq!(
        rows[5]["sidenote"]["rule"],
        json!({"x":19,"y":0,"length":10,"thickness":1})
    );
    assert_eq!(rows[6]["sidenote"]["rule"], Value::Null);
    assert_eq!(
        rows[1]["line"]["clusters"][0]["writing_mode"],
        "vertical-rl"
    );
    assert_eq!(body["spreads"].as_array().expect("spreads").len(), 3);
}

#[test]
fn wire_document_sidenote_reaches_the_lowest_column_from_the_even_page() {
    let mut request = page_request("vertical-rl", [8, 4, 2, 2], [0, 8]);
    request["blocks"] = Value::Array((0..5).map(|i| one_cell(&format!("p{i}"))).collect());
    request["notes"] = json!([measured_note("n", "p4", 1, ("sidenote", 6))]);
    let body = document_body("side-columns", &request).expect("a note on its own");
    let rows = body["lines"].as_array().expect("all lines");
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[4]["page"], 2);
    let n = &rows[5];
    assert_eq!(n["block_id"], "n");
    assert_eq!(
        json!([n["page"], n["column"], n["x"], n["y"]]),
        json!([3, 1, 0, 42])
    );
    assert_eq!(
        n["sidenote"]["rule"],
        json!({"x":10,"y":40,"length":10,"thickness":1})
    );
}

#[test]
fn wire_document_sidenote_keeps_surplus_after_the_note_before_a_page_break() {
    for (boundary, count, page) in [
        ("page", 1, 3),
        ("page", 2, 4),
        ("recto", 2, 5),
        ("verso", 2, 4),
    ] {
        let mut request = page_request("vertical-rl", [8, 4, 2, 1], [0, 0]);
        let mut head = heading_block(1, false);
        head["break_before"] = json!(boundary);
        let mut first = heading_block(1, false);
        first["id"] = json!("opening");
        request["blocks"] = json!([first, one_cell("a"), one_cell("b"), head, one_cell("c")]);
        request["notes"] = json!([measured_note("n", "b", count, ("sidenote", 3))]);
        let body = document_body("side-break", &request).expect("new section");
        let rows = body["lines"].as_array().expect("all lines");
        assert_eq!(rows.len(), 5 + count);
        for (i, r) in rows.iter().skip(3).take(count).enumerate() {
            assert_eq!(r["block_id"], "n");
            assert_eq!(r["page"], 2 + i);
            assert_eq!(r["x"], 1 + i * 8);
            assert_eq!(r["y"], 2);
            assert_eq!(
                r["sidenote"]["rule"],
                json!({"x":7+i*8,"y":0,"length":10,"thickness":1})
            );
        }
        assert_eq!(rows[3 + count]["block_id"], "heading");
        assert_eq!(rows[3 + count]["page"], page);
    }
}

#[test]
fn wire_document_sidenote_requires_a_vertical_page_and_a_complete_mark() -> io::Result<()> {
    let mut request = page_request("horizontal-tb", [8, 4, 2, 1], [0, 0]);
    request["blocks"] = json!([one_cell("p")]);
    request["notes"] = json!([measured_note("n", "p", 1, ("sidenote", 6))]);
    check_document_failure(
        "horizontal-side",
        &request,
        "a sidenote requires a vertical page",
    )?;
    request["writing_mode"] = json!("vertical-rl");
    request["notes"][0]["anchor"]["offset"] = json!(-1);
    check_document_failure("bad-mark", &request, "invalid sidenote")?;
    Ok(())
}

#[test]
fn wire_document_sidenote_refuses_a_line_that_cannot_fit_an_empty_column() {
    let mut request = page_request("vertical-rl", [8, 4, 2, 1], [0, 0]);
    request["blocks"] = json!([one_cell("p")]);
    request["notes"] = json!([measured_note("n", "p", 1, ("sidenote", 6))]);
    request["notes"][0]["text"]["size"]["block"] = json!(16);
    assert_eq!(
        document_body("deep-side", &request).expect("refusal"),
        json!({"refusal":{"block_id":"n","code":"layout.sidenote-does-not-fit","range":[0,3]}})
    );
}

#[test]
fn wire_document_sidenote_waits_for_a_column_with_room_after_a_table() {
    let mut request = page_request("vertical-rl", [8, 4, 2, 1], [1, 8]);
    let paragraph = measured_note("body", "p", 3, ("paragraph", 8));
    request["blocks"] = json!([measured_block("p", &paragraph["text"])]);
    request["notes"] = json!([measured_note("n", "p", 1, ("sidenote", 5))]);
    request["tables"] = json!([{"id":"t","anchor":{"block_id":"p","offset":3},
        "inline":20,"rows":[12,12,12,12,12,12],"gap":1}]);
    let body = document_body("table-side", &request).expect("split table");
    let rows = body["lines"].as_array().expect("body, table and note");
    let note = rows
        .iter()
        .find(|r| r["block_id"] == "n")
        .expect("sidenote");
    for part in rows
        .iter()
        .filter(|r| r["block_id"] == "t" && r["page"] == note["page"])
    {
        assert!(part["x"].as_i64() > note["sidenote"]["rule"]["x"].as_i64());
    }
    assert_eq!(rows.len(), 10);
    assert_eq!(
        json!([note["page"], note["x"], note["sidenote"]["rule"]["x"]]),
        json!([9, 0, 9])
    );
}

#[test]
fn wire_document_checks_the_recorded_grid_before_blocks() -> io::Result<()> {
    let mut page = page_request("horizontal-tb", [8, 4, 4, 1], [4, 8]);
    page["blocks"] = json!([one_cell("p")]);
    let actual = document_body("grid-record", &page)?;
    let continuous = json!({"grid":null,"lines":[],"spreads":[],"diagnostics":[]});
    let mut missing = page.clone();
    missing.as_object_mut().expect("request").remove("blocks");
    let mut record = document_message("grid", "request", &missing);
    record["rules"] = json!(["grid"]);
    let mut check = |request: &Value, expected: &Value, reason: &str| {
        record["request"] = request.clone();
        record["expected"] = expected.clone();
        check_record_failure("recorded-grid", &record.to_string(), reason)
    };
    let mismatch = "invalid expected response";
    check(&missing, &continuous, mismatch)?;
    check(&missing, &actual, "invalid blocks")?;
    let mut wrong = actual.clone();
    wrong["grid"]["height"] = json!(17);
    check(&missing, &wrong, mismatch)?;
    check(
        &json!({"writing_mode":"horizontal-tb","line_extent":8}),
        &actual,
        mismatch,
    )?;
    let mut invalid = page.clone();
    invalid["writing_mode"] = json!("unsupported");
    check(&invalid, &continuous, "invalid writing_mode")?;
    let mut unreadable = page;
    unreadable["page"]["em"] = json!(0);
    check(&unreadable, &continuous, "invalid page em")?;
    check(&unreadable, &json!({}), mismatch)
}

fn checked_document_record(id: &str, request: &Value) -> io::Result<Value> {
    let answer = document_body(id, request)?;
    let mut record = document_message(id, "request", request);
    let fields = record
        .as_object_mut()
        .ok_or_else(|| io::Error::other("missing envelope"))?;
    fields.insert("rules".into(), json!(["case"]));
    fields.insert("expected".into(), answer.clone());
    let output = document_exchange(id, record.to_string().as_bytes())?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(io::Error::other(utf8(&output.stderr).into_owned()));
    }
    let response = document_message(id, "response", &answer);
    if utf8(&output.stdout) != format!("{response}\n") {
        return Err(io::Error::other("recorded response differs from layout"));
    }
    Ok(record)
}

#[test]
fn wire_document_rechecks_endnotes_across_columns_pages_and_footnotes() {
    for (mode, columns) in [("horizontal-tb", 1), ("vertical-rl", 2)] {
        let mut page = page_request(mode, [9, 43, 2, columns], [8, 0]);
        page["blocks"] = json!([one_cell("p"), endnote(5), one_cell("after")]);
        let record = checked_document_record("recorded-endnote", &page).expect("endnote");
        let rows = &record["expected"]["lines"];
        assert!(rows[1]["endnote"]["next"].is_array());
        assert!(rows[2]["endnote"]["previous"].is_array());
        assert_eq!(rows[5]["endnote"]["next"], Value::Null);
        for (path, value) in [
            ("/lines/1/endnote/anchor/offset", json!(1)),
            ("/lines/1/endnote/next", Value::Null),
            ("/lines/2/endnote/previous", Value::Null),
            ("/lines/2/endnote/anchor/block_id", json!("after")),
            ("/lines/3/line/range/0", json!(3)),
            ("/lines/5/endnote/next", json!([4, 0])),
            ("/lines/1/measure", json!(0)),
            ("/lines/2/block_id", json!("p")),
        ] {
            let mut invalid = record.clone();
            *invalid["expected"].pointer_mut(path).expect("field") = value;
            check_record_failure(
                "recorded-endnote",
                &invalid.to_string(),
                "invalid expected response",
            )
            .expect(path);
        }
        let mut missing = record;
        missing["expected"]["lines"][1]
            .as_object_mut()
            .expect("row")
            .remove("measure");
        check_record_failure(
            "endnote-width",
            &missing.to_string(),
            "invalid expected response",
        )
        .expect("missing endnote width");
    }
    let mut mixed = page_request("horizontal-tb", [9, 43, 4, 2], [8, 0]);
    mixed["blocks"] = json!([one_cell("p"), endnote(3), one_cell("after")]);
    mixed["notes"] = json!([footnote("foot", "p", 2)]);
    let record = checked_document_record("intervening-footnotes", &mixed).expect("both notes");
    let rows = &record["expected"]["lines"];
    assert_eq!(rows[1]["endnote"]["next"], json!([1, 1]));
    assert!(rows[2]["footnote"].is_object());
    assert_eq!(rows[4]["endnote"]["previous"], json!([1, 0]));
}

#[test]
fn wire_document_rechecks_interlinear_space_in_paginated_rows() {
    for mode in ["horizontal-tb", "vertical-rl"] {
        let page = page_mark(mode, 0, 3, 1);
        let mut record = checked_document_record("recorded-before", &page).expect("interlinear");
        assert_eq!(
            record["expected"]["lines"][0]["interlinear_before"],
            json!(3)
        );
        for value in [
            json!(0),
            json!(-1),
            json!(2_147_483_648_i64),
            Value::Null,
            json!("1"),
            json!(true),
        ] {
            record["expected"]["lines"][0]["interlinear_before"] = value;
            check_record_failure(
                "recorded-before",
                &record.to_string(),
                "invalid expected response",
            )
            .expect("invalid interlinear space");
        }
    }
}

fn recorded_parallel_rows(name: &str) -> io::Result<Value> {
    let page = json!({
        "writing_mode":"vertical-rl",
        "page":{
            "em":8,"characters_per_line":2,"lines_per_column":1,"columns":1,"line_gap":0,"column_gap":0,
            "parallel_area":{"edge":"head","em":4,"characters_per_line":2,"adjustment":"spread"}
        },
        "blocks":[one_cell("before"),one_cell("a"),one_cell("body"),one_cell("b"),one_cell("later")]
    });
    let mut record = checked_document_record(name, &page)?;
    let mark = json!({"block_id":"body","offset":0});
    for (path, start, end, previous, next) in [
        ("/expected/lines/1", 0, 3, Value::Null, json!([4, 0])),
        ("/expected/lines/3", 3, 6, json!([2, 0]), Value::Null),
    ] {
        let row = record
            .pointer_mut(path)
            .ok_or_else(|| io::Error::other("missing line"))?;
        for range in ["/line/range", "/line/clusters/0/range"] {
            *row.pointer_mut(range)
                .ok_or_else(|| io::Error::other("missing range"))? = json!([start, end]);
        }
        let fields = row
            .as_object_mut()
            .ok_or_else(|| io::Error::other("missing row"))?;
        fields.insert("block_id".into(), json!("note"));
        fields.insert("measure".into(), json!(8));
        fields.insert("y".into(), json!(0));
        fields.insert(
            "parallel_note".into(),
            json!({"anchor":mark,"previous":previous,"next":next}),
        );
    }
    Ok(record)
}

#[test]
fn wire_document_accepts_parallel_notes_that_start_on_the_facing_page() {
    let record = recorded_parallel_rows("parallel-rows").expect("measured pages");
    for target in ["body", "before"] {
        let mut valid = record.clone();
        for index in [1, 3] {
            valid["expected"]["lines"][index]["parallel_note"]["anchor"]["block_id"] =
                json!(target);
        }
        let answer =
            document_exchange("parallel-links", valid.to_string().as_bytes()).expect("record");
        assert!(
            answer.status.success(),
            "{target}: {}",
            utf8(&answer.stderr)
        );
        assert_eq!(answer.stderr, Vec::<u8>::new());
    }
    for (path, replacement) in [
        ("/1/parallel_note/anchor/offset", json!(1)),
        ("/1/parallel_note/next", Value::Null),
        ("/1/parallel_note/next", json!([3, 0])),
        ("/3/parallel_note/previous", Value::Null),
        ("/3/parallel_note/next", json!([5, 0])),
        ("/3/parallel_note/anchor/block_id", json!("before")),
        ("/3/line/range/0", json!(2)),
        ("/1/measure", json!(0)),
        ("/3/line/block_extent", json!(0)),
        ("/1/block_id", json!("before")),
    ] {
        let mut bad = record.clone();
        *bad["expected"]["lines"].pointer_mut(path).expect("field") = replacement;
        check_record_failure(
            "parallel-links",
            &bad.to_string(),
            "invalid expected response",
        )
        .expect("invalid parallel note");
    }
    for target in ["later", "absent", "note"] {
        let mut bad = record.clone();
        for index in [1, 3] {
            bad["expected"]["lines"][index]["parallel_note"]["anchor"]["block_id"] = json!(target);
        }
        check_record_failure(
            "parallel-spread",
            &bad.to_string(),
            "invalid expected response",
        )
        .expect("no body mark on the facing page");
    }
    for field in ["sidenote", "footnote", "endnote", "rule", "measure"] {
        let mut bad = record.clone();
        let row = &mut bad["expected"]["lines"][1];
        match field {
            "measure" => {
                row.as_object_mut()
                    .expect("row")
                    .remove(field)
                    .expect("measure");
            },
            "rule" => row["parallel_note"][field] = Value::Null,
            _ => row[field] = row["parallel_note"].clone(),
        }
        check_record_failure(
            "parallel-kind",
            &bad.to_string(),
            "invalid expected response",
        )
        .expect("mixed or incomplete note");
    }
}

#[test]
fn wire_document_rejects_a_parallel_note_before_the_spread_of_its_mark() {
    let mut record = recorded_parallel_rows("opening-row").expect("measured pages");
    let rows = record["expected"]["lines"].as_array_mut().expect("lines");
    rows[..3].rotate_left(1);
    for (index, page) in [1, 2, 3].into_iter().enumerate() {
        rows[index]["page"] = json!(page);
    }
    rows[3]["parallel_note"]["previous"] = json!([1, 0]);
    check_record_failure(
        "opening-note",
        &record.to_string(),
        "invalid expected response",
    )
    .expect("the opening page has no facing page");
}

fn recorded_sidenotes() -> io::Result<Value> {
    let mut page = page_request("vertical-rl", [8, 4, 6, 2], [1, 8]);
    let fields = page
        .as_object_mut()
        .ok_or_else(|| io::Error::other("missing page request"))?;
    fields.insert(
        "blocks".into(),
        json!([one_cell("body"), one_cell("after")]),
    );
    fields.insert(
        "notes".into(),
        json!([
            measured_note("local", "after", 1, ("sidenote", 5)),
            measured_note("n", "body", 2, ("sidenote", 6))
        ]),
    );
    checked_document_record("recorded-sidenotes", &page)
}

#[test]
fn wire_document_rechecks_a_single_margin_note_kind_across_blocks() {
    let record = recorded_sidenotes().expect("sidenotes");
    let rows = &record["expected"]["lines"];
    assert!(rows[2]["sidenote"]["rule"].is_object());
    assert_eq!(rows[3]["block_id"], "n");
    assert_eq!(rows[4]["block_id"], "local");
    for index in 2..=4 {
        let mut mixed = record.clone();
        let row = mixed["expected"]["lines"][index]
            .as_object_mut()
            .expect("note row");
        let data = row.remove("sidenote").expect("sidenote");
        row.insert("footnote".into(), data);
        check_record_failure(
            "mixed-margin-kinds",
            &mixed.to_string(),
            "invalid expected response",
        )
        .expect("mixed margin notes");
    }
}

#[test]
fn wire_document_rechecks_the_outer_edge_of_every_sidenote() {
    let record = recorded_sidenotes().expect("sidenotes");
    for (index, extent) in [(2, 6), (3, 6), (4, 5)] {
        let mut changed = record.clone();
        assert_eq!(
            changed["expected"]["lines"][index]["line"]["block_extent"],
            json!(extent)
        );
        if index > 2 {
            let limit = i32::MAX - extent;
            changed["expected"]["lines"][index]["x"] = json!(limit);
            let accepted = document_exchange("sidenote-limit", changed.to_string().as_bytes())
                .expect("record");
            assert_eq!(
                accepted.status.code(),
                Some(0),
                "{}",
                utf8(&accepted.stderr)
            );
            assert_eq!(accepted.stderr, Vec::<u8>::new());
            changed["expected"]["lines"][index]["x"] = json!(limit + 1);
            check_record_failure(
                "sidenote-overflow",
                &changed.to_string(),
                "invalid expected response",
            )
            .expect("edge exceeds i32");
        }
        let mut flat = record.clone();
        flat["expected"]["lines"][index]["line"]["block_extent"] = json!(0);
        check_record_failure(
            "flat-sidenote",
            &flat.to_string(),
            "invalid expected response",
        )
        .expect("sidenote without depth");
    }
}

#[test]
fn wire_document_rechecks_only_occupied_columns_in_reading_order() {
    for columns in [2, 3] {
        let mut page = page_request("vertical-rl", [8, 4, 2, columns], [1, 8]);
        page["blocks"] = json!([one_cell("body")]);
        page["notes"] = json!([measured_note("n", "body", 2, ("sidenote", 6))]);
        let record = checked_document_record("occupied-columns", &page).expect("sparse columns");
        let spreads = &record["expected"]["spreads"];
        let first = &spreads[0]["pages"][0]["columns"];
        assert_eq!(first[0]["index"], 0);
        assert_eq!(first[1]["index"], columns - 1);
        assert_eq!(
            spreads[1]["pages"][1]["columns"],
            json!([{"index":columns - 1,"lines":[2,3]}])
        );
        for (path, value) in [
            ("/spreads/0/pages/0/columns/1/index", json!(0)),
            ("/spreads/1/pages/1/columns/0/index", json!(0)),
            ("/spreads/1/pages/1/columns/0/lines/0", json!(1)),
            ("/spreads/1/pages/1/columns/0/lines/1", json!(2)),
            ("/lines/2/column", json!(0)),
            ("/lines/2/page", json!(2)),
        ] {
            let mut invalid = record.clone();
            *invalid["expected"]
                .pointer_mut(path)
                .expect("recorded field") = value;
            check_record_failure(
                "sparse-partition",
                &invalid.to_string(),
                "invalid expected response",
            )
            .expect(path);
        }
    }
    let mut page = page_request("vertical-rl", [8, 4, 2, 3], [1, 8]);
    page["blocks"] = json!([one_cell("body")]);
    page["notes"] = json!([measured_note("n", "body", 1, ("sidenote", 6))]);
    let record = checked_document_record("occupied-gap", &page).expect("empty middle column");
    assert_eq!(
        record["expected"]["spreads"][0]["pages"][0]["columns"],
        json!([
            {"index":0,"lines":[0,1]}, {"index":2,"lines":[1,2]}
        ])
    );
    for indices in [[0, 0], [2, 1], [0, 3], [1, i32::MAX], [-1, 1]] {
        let mut invalid = record.clone();
        let body = &mut invalid["expected"];
        for (position, index) in indices.into_iter().enumerate() {
            body["spreads"][0]["pages"][0]["columns"][position]["index"] = json!(index);
            body["lines"][position]["column"] = json!(index);
        }
        check_record_failure(
            "column-order",
            &invalid.to_string(),
            "invalid expected response",
        )
        .expect("columns must increase within the grid");
    }
}

fn script_request(mode: &str, side: &Value, paged: bool, extra: Option<Value>) -> Value {
    let mark = json!({
        "source":"※", "size":{"inline":3,"block":3}, "frame":"full-em",
        "clusters":[{"range":[0,3],"advance":3}]
    });
    let script = json!({"kind":"script","position":side,"range":[0,3],"annotation":mark});
    let mut constructs = vec![script];
    constructs.extend(extra);
    let block = measured_block(
        "p",
        &json!({
            "source":"日日", "size":{"inline":8,"block":8}, "frame":"full-em",
            "clusters":[{"range":[0,3],"advance":8},{"range":[3,6],"advance":8}],
            "constructs":constructs
        }),
    );
    if paged {
        json!({
            "writing_mode":mode, "blocks":[block,one_cell("after")],
            "page":{"em":8,"characters_per_line":5,"lines_per_column":2,"columns":1,"line_gap":4,"column_gap":0}
        })
    } else {
        json!({"writing_mode":mode, "line_extent":40, "blocks":[block]})
    }
}

#[test]
fn wire_document_script_positions_share_the_body_cell() {
    for (mode, direction) in [("horizontal-tb", 1), ("vertical-rl", -1)] {
        for paged in [false, true] {
            for (side, mixed, before, after) in [
                ("subscript", false, 0, 3),
                ("superscript", false, 3, 0),
                ("subscript", true, 4, 3),
                ("superscript", true, 4, 0),
            ] {
                let dots = mixed.then(|| json!({"kind":"emphasis-dots","range":[3,6],"mark":"・"}));
                let request = script_request(mode, &json!(side), paged, dots);
                let body = document_body("script-position", &request).expect("positioned script");
                let row = &body["lines"][0];
                let line = &row["line"];
                let base = &line["clusters"][0];
                let marks = &line["attachments"];
                let mark = if after > 0 { before + 8 } else { before - 3 };
                assert_eq!(base["block"], direction * before);
                assert_eq!(marks[0]["block"], direction * mark);
                assert_eq!(line["block_extent"], before + 8 + after);
                if mixed {
                    assert_eq!(marks[1]["block"], 0);
                }
                if paged {
                    let next = &body["lines"][1];
                    assert_eq!(next["page"], 1);
                    let (axis, coordinate) = if direction == 1 { ("y", 12) } else { ("x", 0) };
                    assert_eq!(next[axis], coordinate);
                }
                let offset = (paged && before > 0).then(|| json!(before));
                assert_eq!(row.get("interlinear_before"), offset.as_ref());
            }
        }
    }
}

#[test]
fn wire_document_accepts_script_positions_only_in_a_document() -> io::Result<()> {
    let reason = "line 3: invalid constructs";
    for position in [Value::Null, json!(false), json!("below"), json!(0)] {
        let request = script_request("horizontal-tb", &position, true, None);
        let message = document_message("script", "request", &request);
        check_diagnostic("invalid-script-position", &message.to_string(), reason)?;
    }
    let mut request = script_request("vertical-rl", &json!("subscript"), false, None);
    let mut paragraph = request["blocks"][0]["text"].clone();
    paragraph["line_extent"] = json!(40);
    let mut envelope = document_message("paragraph-position", "request", &paragraph);
    envelope["protocol"] = json!("jlreq.conformance.paragraph/1");
    check_diagnostic("paragraph-position", &envelope.to_string(), reason)?;
    request["blocks"][0]["text"]["constructs"][0]["kind"] = json!("reference-mark");
    let message = document_message("mark", "request", &request);
    check_diagnostic("mark-position", &message.to_string(), reason)
}

fn suite_command(name: &str, input: &str) -> io::Result<Output> {
    let mut command = conformance();
    command.args(["--", name]);
    if name == "run" {
        command.arg(env!("CARGO_BIN_EXE_jlreq-sample-engine"));
    }
    command.arg("-");
    output_with_stdin(command, "suite-command", input.as_bytes())
}

#[test]
fn validator_reports_ideographic_space_as_invalid_json() {
    let mut cases = include_str!("../suite.ndjson").lines();
    let first = cases.next().expect("first case");
    let second = cases.next().expect("second case");
    let one = parse_json(first).expect("first message");
    let two = parse_json(second).expect("second message");
    let ids = [
        one["id"].as_str().expect("first id"),
        two["id"].as_str().expect("second id"),
    ];
    assert_ne!(ids[0], ids[1]);
    let suite = format!("{first}\n \t\r\n{second}");
    let mut wrong = two.clone();
    wrong["expected"] = Value::Null;
    let mut mixed = parse_json(&utf8(&empty_request(b"mixed"))).expect("valid request");
    mixed["response"] = json!({"lines": [], "diagnostics": []});
    let mut checked = std::collections::BTreeSet::new();
    let missing = "line 3: a suite case needs object-valued request and expected fields";
    for (name, stdout, stderr, diagnostic) in [
        ("list", ids.as_slice(), "", missing),
        ("run", &[], "", missing),
        (
            "validate",
            &[],
            "validated 2 message(s)",
            "line 3: response must be an object",
        ),
    ] {
        let valid = suite_command(name, &suite).expect("valid suite");
        assert_eq!(
            valid.status.code(),
            Some(0),
            "{name} {}",
            utf8(&valid.stderr)
        );
        assert_eq!(
            utf8(&valid.stdout).lines().collect::<Vec<_>>(),
            stdout,
            "{name}"
        );
        assert_eq!(utf8(&valid.stderr).trim(), stderr, "{name}");
        for (input, reason) in [
            ("\u{3000}\n".to_owned(), "line 1: invalid JSON"),
            (
                " \t\n\n".to_owned(),
                "the NDJSON stream contains no messages",
            ),
            (format!("{suite}\n\u{3000}"), "line 4: invalid JSON"),
            (format!("{first}\n\n{wrong}"), diagnostic),
            (
                format!("{first}\n\n{mixed}"),
                "line 3: a protocol message needs exactly one of request or response",
            ),
        ] {
            let output = suite_command(name, &input).expect("malformed suite");
            let message = utf8(&output.stderr);
            assert_eq!(output.status.code(), Some(2), "{name} {reason} {message}");
            assert!(message.contains(reason), "{name} {reason} {message}");
            assert!(output.stdout.is_empty(), "{name} emitted a prefix");
        }
        assert!(checked.insert(name));
    }
    assert_eq!(
        checked,
        std::collections::BTreeSet::from(["list", "run", "validate"]),
        "unchecked suite commands"
    );
}

#[test]
fn sample_engine_matches_the_builtin_black_box_suite() {
    let status = conformance()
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
    let request = r#"{"protocol":"jlreq.conformance.paragraph/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"missing-tab-stop","request":{"source":"A\tB","size":{"inline":1000,"block":1000},"frame":"proportional","clusters":[{"range":[0,1],"advance":500},{"range":[1,2],"advance":500},{"range":[2,3],"advance":500}],"line_extent":5000}}"#;
    let invalid_optional = r#"{"protocol":"jlreq.conformance.paragraph/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"wrong-writing-mode","request":{"source":"a","size":{"inline":1000,"block":1000},"frame":"full-em","clusters":[{"range":[0,1],"advance":500}],"line_extent":1000,"writing_mode":false}}"#;
    for (input, diagnostic) in [
        (request, "input.insufficient-tab-stops"),
        (invalid_optional, "writing_mode must be a string"),
    ] {
        let command = sample_engine();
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
    let command = sample_engine();
    let output =
        output_with_stdin(command, "oversize", &oversized).expect("the sample engine runs");

    assert_eq!(output.status.code(), Some(2));
    assert!(utf8(&output.stderr).contains("input message exceeds the 1048576 byte line limit"));
}

#[test]
fn the_runner_lists_all_document_limits_outside_the_default_suite() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("document-limits.ndjson");
    let built_in = conformance()
        .arg("list")
        .output()
        .expect("run conformance checks");
    let limits = conformance()
        .arg("list")
        .arg(&file)
        .output()
        .expect("run conformance checks");
    let mut ids = std::collections::BTreeSet::new();
    for (source, output, count) in [
        (include_str!("../suite.ndjson"), built_in, 729),
        (
            fs::read_to_string(file).expect("resource cases").as_str(),
            limits,
            21,
        ),
    ] {
        assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
        let actual = utf8(&output.stdout);
        assert_eq!(actual.lines().count(), count);
        assert_eq!(source.lines().count(), count);
        for (id, row) in actual.lines().zip(source.lines()) {
            assert_eq!(parse_json(row).expect("published case")["id"], id);
            assert!(ids.insert(id.to_owned()));
        }
    }
}

fn document_limit_peers() -> io::Result<[PathBuf; 3]> {
    let paths = option_env!("JLREQ_DOCUMENT_PEERS").unwrap_or_default();
    document_peers(paths.as_ref())
}

fn document_limits() -> io::Result<(PathBuf, String)> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("document-limits.ndjson");
    let source = fs::read_to_string(&file)?;
    let size = source.lines().count();
    if size != 21 {
        return Err(io::Error::other(format!(
            "expected 21 resource cases, got {size}"
        )));
    }
    Ok((file, source))
}

fn check_document_limits(engine: &Path) -> io::Result<()> {
    let (file, _) = document_limits()?;
    run_document_limits(engine, &file)
}

fn run_document_limits(engine: &Path, file: &Path) -> io::Result<()> {
    let output = conformance()
        .args(["run", "--verbose"])
        .arg(engine)
        .arg(file)
        .output()?;
    if !output.status.success() || !output.stdout.is_empty() || !output.stderr.is_empty() {
        return Err(io::Error::other(format!(
            "{}: {output:?}",
            engine.display()
        )));
    }
    Ok(())
}

#[test]
#[ignore = "just conform-documents supplies three reference engines and a release build"]
fn document_limits_match_sample() -> io::Result<()> {
    check_document_limits(Path::new(env!("CARGO_BIN_EXE_jlreq-sample-engine")))
}

#[test]
#[ignore = "just conform-documents supplies three reference engines and a release build"]
fn document_limits_match_haskell() -> io::Result<()> {
    let [haskell, _, _] = document_limit_peers()?;
    check_document_limits(&haskell)
}

fn ocaml_limit_streams() -> io::Result<[String; 3]> {
    let (_, source) = document_limits()?;
    let mut rows = source.split_inclusive('\n');
    let permitted = rows.by_ref().take(3).collect();
    let recovery = rows.by_ref().take(15).collect();
    Ok([permitted, recovery, rows.collect()])
}

#[test]
fn the_ocaml_streams_cover_every_document_limit_in_order() {
    let streams = ocaml_limit_streams().expect("read document limits");
    assert_eq!(streams.each_ref().map(|s| s.lines().count()), [3, 15, 3]);
    let (_, source) = document_limits().expect("read document limits");
    assert_eq!(streams.concat(), source);
}

fn check_ocaml_limits(stream: &str) -> io::Result<()> {
    let [_, ocaml, _] = document_limit_peers()?;
    with_suite("ocaml-limits", stream.as_bytes(), |file| {
        run_document_limits(&ocaml, file)
    })
}

#[test]
#[ignore = "just conform-documents supplies three reference engines and a release build"]
fn document_limits_match_ocaml_through_the_widow_budget() -> io::Result<()> {
    let [stream, _, _] = ocaml_limit_streams()?;
    check_ocaml_limits(&stream)
}

#[test]
#[ignore = "just conform-documents supplies three reference engines and a release build"]
fn document_limits_match_ocaml_recovery_after_refusal() -> io::Result<()> {
    let [_, stream, _] = ocaml_limit_streams()?;
    check_ocaml_limits(&stream)
}

#[test]
#[ignore = "just conform-documents supplies three reference engines and a release build"]
fn document_limits_match_ocaml_search_limits() -> io::Result<()> {
    let [_, _, stream] = ocaml_limit_streams()?;
    check_ocaml_limits(&stream)
}

#[test]
#[ignore = "just conform-documents supplies three reference engines and a release build"]
fn document_limits_match_racket() -> io::Result<()> {
    let [_, _, racket] = document_limit_peers()?;
    check_document_limits(&racket)
}

#[test]
fn wire_document_runner_names_the_mismatched_case_and_field() {
    let suite = include_str!("../suite.ndjson")
        .lines()
        .map(parse_json)
        .collect::<Result<Vec<_>, _>>()
        .expect("built-in cases");
    for (id, pointer, wrong, path) in [
        (
            "2.6.2/physical-page-label-exceptions",
            "/spreads/0/pages/0/page_number/text",
            json!("2"),
            r#"$["spreads"][0]["pages"][0]["page_number"]["text"]"#,
        ),
        (
            "2.3.1/three-pages-in-two-spreads-horizontal",
            "/lines/0/x",
            json!(1),
            r#"$["lines"][0]["x"]"#,
        ),
        (
            "4.4.6/single-column-table-refusal",
            "/refusal/block_id",
            json!("plate"),
            r#"$["refusal"]["block_id"]"#,
        ),
    ] {
        let mut case = suite
            .iter()
            .find(|item| item["id"] == id)
            .expect("published document")
            .clone();
        let field = case["expected"]
            .pointer_mut(pointer)
            .expect("response field");
        assert_ne!(*field, wrong);
        *field = wrong;
        let output = with_suite(
            "document-mismatch",
            format!("{case}\n").as_bytes(),
            |file| {
                conformance()
                    .args(["run", "--verbose"])
                    .arg(wire_engine().get_program())
                    .arg(file)
                    .output()
            },
        )
        .expect("check the incorrect response");
        let error = utf8(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{error}");
        assert!(
            error.starts_with(&format!("DIFF {id} path={path} ")),
            "{error}"
        );
    }
}

#[test]
fn runner_returns_one_when_an_engine_differs() {
    let mut case: Value = parse_json(
        include_str!("../suite.ndjson")
            .lines()
            .next()
            .expect("the built-in suite has a first case"),
    )
    .expect("the first built-in case is JSON");
    case["expected"]["lines"][0]["inline_extent"] = Value::from(3999);

    let [brief, verbose] = with_suite("mismatch", format!("{case}\n").as_bytes(), |path| {
        let run = |options: &[&str]| {
            conformance()
                .arg("run")
                .args(options)
                .arg(env!("CARGO_BIN_EXE_jlreq-sample-engine"))
                .arg(path)
                .output()
        };
        Ok([run(&[])?, run(&["--verbose"])?])
    })
    .expect("the conformance runner reads the mismatching suite");
    let id = case["id"].as_str().expect("case id");
    let mismatch = r#" path=$["lines"][0]["inline_extent"] expected=3999 actual=4000"#;
    let mut observed = std::collections::BTreeSet::new();
    for (output, detail) in [(brief, ""), (verbose, mismatch)] {
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(output.stdout, Vec::<u8>::new());
        let diagnostic = utf8(&output.stderr);
        let line = format!("DIFF {id}{detail}");
        assert_eq!(
            diagnostic.lines().collect::<Vec<_>>(),
            [line.as_str(), "1 conformance case(s) differed"],
            "{diagnostic}"
        );
        assert!(observed.insert(diagnostic.contains("path=")));
    }
    assert_eq!(
        observed,
        std::collections::BTreeSet::from([false, true]),
        "unchecked diagnostic mode"
    );
}

#[test]
fn validator_returns_two_for_a_protocol_error() {
    let mixed_bodies = r#"{"protocol":"jlreq.conformance.paragraph/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"mixed-bodies","request":{"source":"a","size":{"inline":1000,"block":1000},"frame":"full-em","clusters":[{"range":[0,1],"advance":500}],"line_extent":1000},"response":null}"#;
    for (input, diagnostic) in [
        ("{}", "protocol is required and must be a string"),
        (mixed_bodies, "exactly one of request or response"),
    ] {
        let output = with_suite("invalid", format!("{input}\n").as_bytes(), |path| {
            conformance().arg("validate").arg(path).output()
        })
        .expect("the conformance validator reads the invalid suite");

        assert_eq!(output.status.code(), Some(2));
        assert!(
            utf8(&output.stderr).contains(diagnostic),
            "stderr reports the protocol error"
        );
    }
}

#[test]
fn validator_requires_one_body_in_both_protocols() {
    let mut observed = std::collections::BTreeSet::new();
    let paragraph = parse_json(&utf8(&empty_request(b"p"))).expect("paragraph request");
    let document = document_message(
        "d",
        "request",
        &page_request("horizontal-tb", [8, 19, 40, 2], [4, 16]),
    );
    for (template, response) in [
        (paragraph, json!({"lines": [], "diagnostics": []})),
        (
            document,
            json!({
                "lines": [], "diagnostics": [], "spreads": [],
                "grid": {"width": 320, "height": 476, "line_extent": 152}
            }),
        ),
    ] {
        let mut neither = template.clone();
        neither
            .as_object_mut()
            .expect("protocol message")
            .remove("request");
        let mut answer = neither.clone();
        answer["response"].clone_from(&response);
        let mut both = template.clone();
        both["response"] = response;
        let valid = "validated 1 message(s)";
        let invalid = "exactly one of request or response";
        for (envelope, status, diagnostic) in [
            (neither, 2, invalid),
            (template, 0, valid),
            (answer, 0, valid),
            (both, 2, invalid),
        ] {
            let output = suite_command("validate", &envelope.to_string()).expect("validator");
            let error = utf8(&output.stderr);
            assert_eq!(output.status.code(), Some(status), "{envelope} {error}");
            assert!(error.contains(diagnostic), "{envelope} {error}");
            assert_eq!(output.stdout, Vec::<u8>::new());
            let version = envelope["protocol"].as_str().expect("protocol");
            let key = (
                version.to_owned(),
                envelope.get("request").is_some(),
                envelope.get("response").is_some(),
            );
            assert!(observed.insert(key), "{envelope}");
        }
    }
    let expected = [
        "jlreq.conformance.paragraph/1",
        "jlreq.conformance.document/1",
    ]
    .into_iter()
    .flat_map(|version| (0..4).map(move |bits| (version.to_owned(), bits & 1 != 0, bits & 2 != 0)));
    assert_eq!(observed, expected.collect(), "missing body combinations");
}

#[test]
fn cli_help_version_and_stdin_contract_are_executable() {
    let invalid = conformance()
        .args(["--", "--help"])
        .output()
        .expect("literal command");
    assert_eq!(invalid.status.code(), Some(2));
    assert_eq!(invalid.stdout, Vec::<u8>::new());
    assert!(utf8(&invalid.stderr).contains("unknown command \"--help\""));

    let help = conformance()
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

    let version = conformance()
        .arg("--version")
        .output()
        .expect("version command starts");
    assert_eq!(version.status.code(), Some(0));
    assert_eq!(utf8(&version.stdout).trim(), "jlreq-conformance 0.1.0");

    let mut request: Value = parse_json(
        include_str!("../suite.ndjson")
            .lines()
            .next()
            .expect("built-in suite has a case"),
    )
    .expect("built-in case JSON");
    let object = request.as_object_mut().expect("case object");
    object.remove("rules");
    object.remove("expected");

    let mut command = conformance();
    command.arg("validate");
    let output = output_with_stdin(command, "validate-stdin", format!("{request}\n").as_bytes())
        .expect("stdin validator runs");
    assert_eq!(output.status.code(), Some(0), "{}", utf8(&output.stderr));
    assert!(utf8(&output.stderr).contains("validated 1 message(s)"));
}
