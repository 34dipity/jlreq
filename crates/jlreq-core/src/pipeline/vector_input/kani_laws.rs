// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::VectorLine;

#[kani::proof]
#[kani::unwind(64)]
fn vector_distance_reports_exact_or_out_of_range_results() {
    let from = kani::any::<i64>();
    let to = kani::any::<i64>();
    let number = kani::any::<usize>();
    let input = VectorLine {
        number,
        text: "distance-token",
    };
    let result = input.distance("distance", from, to);
    let difference = i128::from(to) - i128::from(from);
    let admitted = difference >= i128::from(i64::MIN) && difference <= i128::from(i64::MAX);
    let exact = match &result {
        Ok(value) => admitted && i128::from(*value) == difference,
        Err(_) => !admitted,
    };
    kani::assert(
        exact,
        "jlreq-law-assertion:vector-distance-result-matches-i128-admission",
    );
    let diagnostic = match &result {
        Ok(_) => true,
        Err(error) => {
            error.line == number && error.context == "distance" && error.token == "distance-token"
        },
    };
    kani::assert(
        diagnostic,
        "jlreq-law-assertion:vector-distance-overflow-keeps-diagnostic-location",
    );
    kani::cover!(result.is_ok(), "jlreq-law-branch:vector-distance-success");
    kani::cover!(result.is_err(), "jlreq-law-branch:vector-distance-overflow");
    kani::cover!(
        difference > i128::from(i64::MAX),
        "jlreq-law-branch:vector-distance-positive-overflow"
    );
    kani::cover!(
        difference < i128::from(i64::MIN),
        "jlreq-law-branch:vector-distance-negative-overflow"
    );
    kani::cover!(
        number == usize::MAX && result.is_err(),
        "jlreq-law-branch:vector-distance-largest-line"
    );
    kani::cover!(true, "jlreq-law-reached");
}
