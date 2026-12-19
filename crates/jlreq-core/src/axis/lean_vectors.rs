// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare the production narrowing operation with `Jlreq.Contract.clampSigned 32`.

const VECTORS: &str = include_str!("../../../../proofs/lean/vectors/narrow.tsv");

#[test]
fn narrow_answers_every_row_as_the_lean_model_does() {
    let mut rows = VECTORS.lines();
    assert_eq!(rows.next(), Some("value\tclamped"));
    assert!(rows.clone().count() > 350);
    for row in rows {
        let (value, expected) = row.split_once('\t').expect("two columns");
        let input = value.parse::<i64>().expect("signed 64-bit input");
        let result = expected.parse::<i32>().expect("signed 32-bit result");
        assert_eq!(super::narrow(input), result, "narrow({input})");
    }
}
