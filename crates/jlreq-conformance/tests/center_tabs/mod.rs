// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Value, json, wire_layout};

type PrefixCase = (&'static str, Value, u32, i32, i32);

fn prefix_cases() -> [PrefixCase; 8] {
    [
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
    ]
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
        for (first, leading, measure, expected, origin) in prefix_cases() {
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
