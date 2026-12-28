// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Value, center_request, json, wire_layout};

type PrefixCase = (&'static str, Value, u32, i32, i32);

pub(super) fn prefix_cases() -> [PrefixCase; 8] {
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
