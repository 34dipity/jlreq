// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Checked page translations over the full domain of signed coordinates.

use super::{Fixed26_6, Translation};
use crate::LayoutError;

#[kani::proof]
#[kani::unwind(40)]
fn page_translation_preserves_distances_or_reports_overflow() {
    let start: i32 = kani::any();
    let end: i32 = kani::any();
    let cell: i32 = kani::any();
    let delta = Translation::between(Fixed26_6::from_raw(start), end);
    kani::assert(
        delta.is_ok(),
        "jlreq-law-assertion:page-displacement-is-representable",
    );
    let Ok(shift) = delta else {
        return;
    };
    let point = Translation::add(cell, shift);
    let exact = i128::from(cell) + i128::from(end) - i128::from(start);
    let expected = i32::try_from(exact);
    kani::assert(
        match (point, expected) {
            (Ok(actual), Ok(value)) => actual == value,
            (Err(LayoutError::InvalidDocument { code, .. }), Err(_)) => {
                code == "document.page-coordinate-overflow"
            },
            _ => false,
        },
        "jlreq-law-assertion:page-displacement-is-exact-or-refused",
    );
    kani::cover!(
        exact < i128::from(i32::MIN),
        "jlreq-law-branch:page-coordinate-below-minimum"
    );
    kani::cover!(
        exact > i128::from(i32::MAX),
        "jlreq-law-branch:page-coordinate-above-maximum"
    );
    kani::cover!(
        end < start && cell == start,
        "jlreq-law-branch:vertical-origin-moves-left"
    );
    kani::cover!(
        end > start && cell == start,
        "jlreq-law-branch:horizontal-origin-moves-down"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(40)]
fn interlinear_translation_is_exact_or_refused() {
    let edge: i32 = kani::any();
    let distance: i32 = kani::any();
    let vertical: bool = kani::any();
    let before = crate::units::block_extent(distance);
    let moved = Translation::interlinear(edge, before, vertical);
    let exact = if vertical {
        i64::from(edge) + i64::from(distance)
    } else {
        i64::from(edge) - i64::from(distance)
    };
    kani::assert(
        match (moved, i32::try_from(exact)) {
            (Ok(actual), Ok(expected)) => actual == expected,
            (Err(LayoutError::InvalidDocument { code, .. }), Err(_)) => {
                code == "document.page-coordinate-overflow"
            },
            _ => false,
        },
        "jlreq-law-assertion:interlinear-shift-or-overflow",
    );
    kani::cover!(
        vertical && distance > 0 && exact > i64::from(i32::MAX),
        "jlreq-law-branch:interlinear-right-overflow"
    );
    kani::cover!(
        !vertical && distance > 0 && exact < i64::from(i32::MIN),
        "jlreq-law-branch:interlinear-top-overflow"
    );
    kani::cover!(
        vertical && edge == 24 && distance == 8 && exact == 32,
        "jlreq-law-branch:interlinear-right"
    );
    kani::cover!(
        !vertical && edge == 0 && distance == 8 && exact == -8,
        "jlreq-law-branch:interlinear-top"
    );
    kani::cover!(true, "jlreq-law-reached");
}
