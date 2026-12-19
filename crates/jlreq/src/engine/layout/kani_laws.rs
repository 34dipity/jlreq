// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Proof of the native reservation result's typed refusal contract.

use super::reservation_result;
use crate::LayoutError;

#[kani::proof]
fn reservation_refusal_preserves_requested_codepoints() {
    let accepted: bool = kani::any();
    let requested_codepoints: usize = kani::any();
    let result = reservation_result(accepted, requested_codepoints);
    kani::assert(
        result.is_ok() == accepted,
        "jlreq-law-assertion:reservation-acceptance-is-preserved",
    );
    match result {
        Ok(()) => kani::assert(
            accepted,
            "jlreq-law-assertion:only-native-success-is-accepted",
        ),
        Err(LayoutError::ShapingBufferReservation {
            requested_codepoints: held,
        }) => kani::assert(
            !accepted && held == requested_codepoints,
            "jlreq-law-assertion:reservation-refusal-retains-the-request",
        ),
        Err(_) => {},
    }
    kani::assert(
        result.is_ok() || matches!(result, Err(LayoutError::ShapingBufferReservation { .. })),
        "jlreq-law-assertion:reservation-refusal-has-its-own-kind",
    );
    kani::cover!(accepted, "jlreq-law-branch:native-success-is-reachable");
    kani::cover!(!accepted, "jlreq-law-branch:native-refusal-is-reachable");
    kani::cover!(
        !accepted && requested_codepoints == usize::MAX,
        "jlreq-law-branch:the-largest-request-is-preserved"
    );
    kani::cover!(
        accepted && requested_codepoints == 0,
        "jlreq-law-branch:an-empty-request-can-succeed"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn margin_objects_keep_exact_origins_and_logical_sizes() {
    use crate::units::{block_extent, inline_extent};
    use crate::{Rect, WritingMode};
    let (x, y, w, h): (i32, i32, i32, i32) = kani::any();
    let vertical: bool = kani::any();
    let mode = if vertical {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    let result = super::labels::measured_object(mode, Rect::from_fixed(x, y, w, h));
    kani::assert(
        result.is_ok() == (w > 0 && h > 0),
        "jlreq-law-assertion:positive-rectangle-only",
    );
    let rejected = result.is_err();
    match result {
        Err(error) => kani::assert(
            error.code() == jlreq_core::InputErrorCode::InvalidSize,
            "jlreq-law-assertion:invalid-rectangle-code",
        ),
        Ok((origin, size)) => {
            kani::assert(origin == (x, y), "jlreq-law-assertion:fixed-page-point");
            let valid = if vertical {
                size.inline() == inline_extent(h) && size.block() == block_extent(w)
            } else {
                size.inline() == inline_extent(w) && size.block() == block_extent(h)
            };
            kani::assert(
                valid,
                "jlreq-law-assertion:logical-axes-match-the-rectangle",
            );
            kani::cover!(vertical && w > h, "jlreq-law-branch:vertical-nonsquare");
            kani::cover!(!vertical && w < h, "jlreq-law-branch:horizontal-nonsquare");
        },
    }
    kani::cover!(rejected, "jlreq-law-branch:empty-object");
    kani::cover!(true, "jlreq-law-reached");
}
