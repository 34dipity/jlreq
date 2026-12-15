// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Endnote, PageGrid, inline_extent};

#[kani::proof]
fn endnote_measures_respect_the_selected_count_and_indent() {
    let Ok(grid) = PageGrid::new(9, 43, 1, 1) else {
        return;
    };
    let count: i32 = kani::any();
    let single: bool = kani::any();
    let continuation: bool = kani::any();
    let explicit: bool = kani::any();
    let format = if single {
        Endnote::new().with_single_cell_indent()
    } else {
        Endnote::new()
    };
    let chosen = if explicit {
        match format.with_first_line_characters(count) {
            Ok(note) => Some(note),
            Err(error) => {
                kani::assert(
                    count <= 0 && error.code() == crate::model::InputErrorCode::InvalidSize,
                    "jlreq-law-assertion:endnote-invalid-count",
                );
                None
            },
        }
    } else {
        Some(format)
    };
    let actual = chosen.and_then(|note| note.measure(grid, inline_extent(7), continuation));
    let first = if explicit { count } else { 53 };
    let extra = if !continuation {
        0
    } else if single {
        1
    } else {
        2
    };
    let expected = if first > extra && first <= 387 / 7 {
        let length = (first - extra) * 7;
        Some((inline_extent(length), inline_extent(387 - length)))
    } else {
        None
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:endnote-keeps-the-last-cell-at-the-edge",
    );
    kani::cover!(
        !explicit && !continuation && actual.is_some(),
        "jlreq-law-branch:endnote-default"
    );
    kani::cover!(
        explicit && count == 52 && continuation && !single && actual.is_some(),
        "jlreq-law-branch:endnote-two-cells"
    );
    kani::cover!(
        explicit && count == 52 && continuation && single && actual.is_some(),
        "jlreq-law-branch:endnote-one-cell"
    );
    kani::cover!(
        explicit && count == i32::MAX && actual.is_none(),
        "jlreq-law-branch:endnote-overflow"
    );
    kani::cover!(
        explicit && count == 2 && continuation && !single && actual.is_none(),
        "jlreq-law-branch:endnote-no-cell"
    );
    kani::cover!(true, "jlreq-law-reached");
}
