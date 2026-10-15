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
