// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check every combination of the published policy choices.

use super::{EVERY_ANSWER, Style};

#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    accepted: usize,
    grouped_numeral: usize,
    relaxation: usize,
}

#[test]
#[ignore = "just conform-styles checks all 169869312 combinations in release mode"]
fn every_style_has_the_required_outcome() {
    let total: usize = EVERY_ANSWER
        .iter()
        .map(|(_, values)| values.len())
        .product();
    assert_eq!(total, 169_869_312);
    let mut counts = Counts::default();
    for (name, values) in EVERY_ANSWER {
        for value in values {
            let builder = Style::builder()
                .answer(name, value)
                .expect("permitted answer");
            match builder.build() {
                Ok(_) => counts.accepted += 1,
                Err(error) if error.code() == "style.very-strict-grouped-numeral" => {
                    counts.grouped_numeral += 1;
                },
                Err(error) if error.code() == "style.very-strict-relaxation" => {
                    counts.relaxation += 1;
                },
                Err(error) => panic!("{name}={value}: {error}"),
            }
        }
    }
    assert_eq!(
        counts,
        Counts {
            accepted: 138_018_816,
            grouped_numeral: 21_233_664,
            relaxation: 10_616_832,
        }
    );
}
